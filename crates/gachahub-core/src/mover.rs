//! Move a game installation to another folder or drive (e.g. SSD → SSD).
//!
//! Same drive: a single rename (instant). Different drive: every file is
//! copied with progress, sizes are checked, and only then is the source
//! deleted. If anything fails or the user cancels, the partial copy is
//! removed and the original stays untouched.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// Folder the game ends up in: `<target_parent>/<name of the install folder>`.
pub fn destination(source: &Path, target_parent: &Path) -> Result<PathBuf, String> {
    let name = source.file_name().ok_or("the install folder has no name")?;
    Ok(target_parent.join(name))
}

/// Total size and file count of a folder (symlinks are not followed).
pub fn folder_size(dir: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// Free space on the drive that holds `path` (or its closest existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path.to_path_buf();
    while !p.exists() {
        p = p.parent()?.to_path_buf();
    }
    let p = fs::canonicalize(&p).unwrap_or(p);
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| p.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// Canonical form of a path that may not exist yet: the closest existing
/// ancestor is canonicalised and the rest appended. Keeps comparisons valid
/// on Windows, where canonical paths carry a `\\?\` prefix.
fn canon(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = fs::canonicalize(&cur) {
            return rest
                .iter()
                .rev()
                .fold(c, |acc: PathBuf, part| acc.join(part));
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                cur = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// Checks before moving: source exists, target is free and not inside the source.
pub fn check(source: &Path, dest: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Err(format!("{} does not exist", source.display()));
    }
    let src = canon(source);
    let parent = dest.parent().ok_or("invalid target folder")?;
    let parent_c = canon(parent);
    if parent_c.starts_with(&src) {
        return Err("the target folder is inside the game folder".into());
    }
    if parent_c.join(dest.file_name().unwrap_or_default()) == src {
        return Err("the game is already in this folder".into());
    }
    if dest.exists()
        && fs::read_dir(dest)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "{} already exists and is not empty",
            dest.display()
        ));
    }
    Ok(())
}

/// Move `source` to `dest`. `progress(copied, total)` is called while copying.
/// Returns Err("cancelled") when `cancel` was set; the source is then intact.
pub fn move_dir(
    source: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<(), String> {
    check(source, dest)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    // same drive: instant rename
    if dest.exists() {
        let _ = fs::remove_dir(dest); // empty target folder
    }
    if fs::rename(source, dest).is_ok() {
        let (total, _) = folder_size(dest);
        progress(total, total);
        return Ok(());
    }
    // different drive: copy, verify, then delete the source
    let (total, _) = folder_size(source);
    if let Some(free) = free_space(dest) {
        if free < total {
            return Err(format!(
                "not enough free space on the target drive ({:.1} GB needed, {:.1} GB free)",
                total as f64 / 1e9,
                free as f64 / 1e9
            ));
        }
    }
    let mut copied = 0u64;
    let result = copy_tree(source, dest, cancel, &mut |n| {
        copied += n;
        progress(copied, total);
    });
    if let Err(e) = result {
        let _ = fs::remove_dir_all(dest);
        return Err(e);
    }
    let (dest_bytes, _) = folder_size(dest);
    if dest_bytes != total {
        let _ = fs::remove_dir_all(dest);
        return Err(format!(
            "copy incomplete ({dest_bytes} of {total} bytes) – the original was kept"
        ));
    }
    fs::remove_dir_all(source).map_err(|e| {
        format!(
            "the game was copied, but the old folder could not be removed ({e}) – delete {} manually",
            source.display()
        )
    })
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            copy_tree(&from, &to, cancel, progress)?;
        } else if ft.is_symlink() {
            copy_symlink(&from, &to)?;
        } else {
            copy_file(&from, &to, cancel, progress)?;
        }
    }
    Ok(())
}

fn copy_file(
    from: &Path,
    to: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", from.display());
    let mut input = fs::File::open(from).map_err(err)?;
    let mut output = fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut buf = vec![0u8; 4 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let n = input.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        output
            .write_all(&buf[..n])
            .map_err(|e| format!("{}: {e}", to.display()))?;
        progress(n as u64);
    }
    output
        .flush()
        .map_err(|e| format!("{}: {e}", to.display()))?;
    if let Ok(meta) = fs::metadata(from) {
        let _ = output.set_permissions(meta.permissions());
        if let Ok(modified) = meta.modified() {
            let _ = output.set_modified(modified);
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(from: &Path, to: &Path) -> Result<(), String> {
    let target = fs::read_link(from).map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink(target, to).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn copy_symlink(from: &Path, to: &Path) -> Result<(), String> {
    // links inside game folders are rare on Windows: copy what they point to
    if from.is_dir() {
        let never = AtomicBool::new(false);
        copy_tree(from, to, &never, &mut |_| {})
    } else {
        fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Rewrite `path` if it lies inside `old_root` (used for exe/mod paths).
pub fn rebase(path: &str, old_root: &Path, new_root: &Path) -> Option<String> {
    let p = crate::expand_user(path);
    let rest = p.strip_prefix(old_root).ok()?;
    Some(new_root.join(rest).to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gachahub-move-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn game(dir: &Path) {
        fs::create_dir_all(dir.join("Game/Data")).unwrap();
        fs::write(dir.join("Game/Game.exe"), vec![7u8; 300_000]).unwrap();
        fs::write(dir.join("Game/Data/a.pak"), b"pak").unwrap();
        fs::create_dir_all(dir.join("empty")).unwrap();
    }

    #[test]
    fn moves_by_rename_and_by_copy() {
        let root = tmp("a");
        let src = root.join("genshin");
        game(&src);
        let target = root.join("other-drive");
        let dest = destination(&src, &target).unwrap();
        let never = AtomicBool::new(false);
        let last = std::cell::Cell::new((0, 0));
        move_dir(&src, &dest, &never, &|d, t| last.set((d, t))).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read(dest.join("Game/Data/a.pak")).unwrap(), b"pak");
        assert_eq!(last.get().0, last.get().1);

        // copy path (exercised directly – a real second drive is not available in tests)
        let copy = root.join("copy");
        let mut n = 0;
        copy_tree(&dest, &copy, &never, &mut |b| n += b).unwrap();
        assert_eq!(n, 300_003);
        assert!(copy.join("empty").is_dir());
        assert_eq!(folder_size(&copy), folder_size(&dest));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_bad_targets_and_cancels_cleanly() {
        let root = tmp("b");
        let src = root.join("hsr");
        game(&src);
        // inside itself
        assert!(check(&src, &src.join("sub").join("hsr")).is_err());
        // same place
        assert!(check(&src, &root.join("hsr")).is_err());
        // occupied target
        let busy = root.join("busy");
        fs::create_dir_all(busy.join("hsr")).unwrap();
        fs::write(busy.join("hsr/x"), b"x").unwrap();
        assert!(check(&src, &busy.join("hsr")).is_err());
        // cancelled copy leaves nothing behind
        let cancel = AtomicBool::new(true);
        let res = copy_tree(&src, &root.join("cancelled"), &cancel, &mut |_| {});
        assert_eq!(res.unwrap_err(), "cancelled");
        assert!(src.join("Game/Game.exe").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rebases_paths() {
        let old = Path::new("/games/genshin");
        let new = Path::new("/ssd2/genshin");
        assert_eq!(
            rebase(
                "/games/genshin/Genshin Impact game/GenshinImpact.exe",
                old,
                new
            )
            .map(PathBuf::from),
            Some(new.join("Genshin Impact game").join("GenshinImpact.exe"))
        );
        assert_eq!(rebase("/elsewhere/Mods", old, new), None);
    }
}

#[cfg(all(test, unix))]
mod cross_device {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// Real copy path: /dev/shm (tmpfs) is a different file system than the temp dir.
    #[test]
    fn moves_across_file_systems() {
        let shm = Path::new("/dev/shm");
        let tmp = std::env::temp_dir();
        let (Ok(a), Ok(b)) = (fs::metadata(shm), fs::metadata(&tmp)) else {
            return;
        };
        if a.dev() == b.dev() {
            return; // same device here – nothing to test
        }
        let id = uuid::Uuid::new_v4();
        let src = tmp.join(format!("gachahub-xdev-{id}")).join("zzz");
        fs::create_dir_all(src.join("ZenlessZoneZero_Data")).unwrap();
        fs::write(src.join("ZenlessZoneZero.exe"), vec![1u8; 2_000_000]).unwrap();
        fs::write(src.join("ZenlessZoneZero_Data/x.blk"), vec![2u8; 123]).unwrap();
        std::os::unix::fs::symlink("ZenlessZoneZero.exe", src.join("link.exe")).unwrap();
        let parent = shm.join(format!("gachahub-xdev-{id}"));
        let dest = destination(&src, &parent).unwrap();
        let never = AtomicBool::new(false);
        let calls = std::cell::Cell::new(0);
        move_dir(&src, &dest, &never, &|_, _| calls.set(calls.get() + 1)).unwrap();
        assert!(!src.exists(), "source removed after copy");
        assert_eq!(
            fs::read(dest.join("ZenlessZoneZero_Data/x.blk")).unwrap(),
            vec![2u8; 123]
        );
        assert_eq!(
            fs::read_link(dest.join("link.exe")).unwrap(),
            Path::new("ZenlessZoneZero.exe")
        );
        assert!(calls.get() > 1, "progress reported while copying");
        let _ = fs::remove_dir_all(&parent);
        let _ = fs::remove_dir_all(src.parent().unwrap());
    }
}

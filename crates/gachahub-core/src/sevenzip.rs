//! 7-Zip for unpacking installers and archives.
//!
//! Uses a system 7-Zip (`7zz`, `7z`, `7za`, or `Program Files\7-Zip` on Windows)
//! and otherwise downloads the official stand-alone Linux build (`7zz`) from
//! 7-zip.org into `~/.local/share/gachahub/tools/7zip/` – SteamOS has no 7-Zip.

use std::path::{Path, PathBuf};

/// Official 7-Zip for Linux x86-64 (stand-alone `7zz`, no dependencies).
const LINUX_BUILD: &str = "https://www.7-zip.org/a/7z2409-linux-x64.tar.xz";

fn managed() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/share/gachahub/tools/7zip/7zz"))
}

/// A working 7-Zip, if one is present.
pub fn find() -> Option<String> {
    crate::mod_manager::find_7zip().or_else(|| {
        let p = managed()?;
        p.is_file().then(|| p.to_string_lossy().into_owned())
    })
}

async fn download_linux() -> Result<String, String> {
    let target = managed().ok_or("home directory not found")?;
    let client = reqwest::Client::builder()
        .user_agent(crate::USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(LINUX_BUILD)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("7-Zip download: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("7-Zip download: {e}"))?;
    let mut archive = tar::Archive::new(xz2::read::XzDecoder::new(std::io::Cursor::new(
        bytes.to_vec(),
    )));
    let dir = target.parent().ok_or("bad tools path")?.to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        if path.file_name().is_some_and(|n| n == "7zz") {
            let tmp = dir.join("7zz.part");
            entry.unpack(&tmp).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
            }
            std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
            return Ok(target.to_string_lossy().into_owned());
        }
    }
    Err("7-Zip download: 7zz missing in the archive".into())
}

/// A working 7-Zip, downloading the official build on Linux if none is installed (blocking).
pub fn ensure_blocking() -> Result<String, String> {
    if let Some(p) = find() {
        return Ok(p);
    }
    if !cfg!(target_os = "linux") {
        return Err("7-Zip was not found – please install it from 7-zip.org".into());
    }
    match tokio::runtime::Handle::try_current() {
        Ok(h) => h.block_on(download_linux()),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(download_linux()),
    }
}

/// Unpack `archive` into `dest` (created if needed).
pub fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let tool = ensure_blocking()?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let out = std::process::Command::new(&tool)
        .arg("x")
        .arg("-y")
        .arg(format!("-o{}", dest.display()))
        .arg(archive)
        .output()
        .map_err(|e| format!("7-Zip: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "7-Zip could not unpack {}: {}",
            archive.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Real-server check: the official Linux build downloads and runs.
#[cfg(all(test, target_os = "linux"))]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_sevenzip_download() {
        let home = std::env::temp_dir().join(format!("gachahub-7z-{}", std::process::id()));
        std::env::set_var("HOME", &home);
        let p = super::download_linux().await.unwrap();
        let out = std::process::Command::new(&p).arg("i").output().unwrap();
        println!(
            "LIVE 7zip: {p} → {}",
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .take(2)
                .collect::<Vec<_>>()
                .join(" | ")
        );
        assert!(out.status.success());
        let _ = std::fs::remove_dir_all(&home);
    }
}

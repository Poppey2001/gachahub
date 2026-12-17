//! umu-launcher: runs Windows games with Proton outside of Steam (Linux).
//!
//! SteamOS (Steam Deck) and many distributions do not ship `umu-run`, and the
//! Steam Deck's root file system is read-only. GachaHub therefore downloads the
//! official self-contained "zipapp" build of umu-launcher from its GitHub
//! releases into `~/.local/share/gachahub/tools/umu/` and uses it when no
//! system-wide `umu-run` exists. It only needs `python3`, which SteamOS has.

use std::path::{Path, PathBuf};

const RELEASES: &str =
    "https://api.github.com/repos/Open-Wine-Components/umu-launcher/releases/latest";

/// Folder of GachaHub's own umu-launcher copy.
pub fn managed_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/share/gachahub/tools/umu"))
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

fn find_file(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_file() && e.file_name() == name {
            return Some(p);
        }
        if p.is_dir() && depth > 0 {
            if let Some(found) = find_file(&p, name, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

/// `umu-run` to use: system-wide first, then GachaHub's own copy.
pub fn find() -> Option<PathBuf> {
    in_path("umu-run").or_else(|| find_file(&managed_dir()?, "umu-run", 4))
}

/// Name of the zipapp release asset (`umu-launcher-1.2.9-zipapp.tar`).
pub fn pick_asset(release: &serde_json::Value) -> Option<(String, String)> {
    release["assets"]
        .as_array()?
        .iter()
        .filter_map(|a| {
            Some((
                a["name"].as_str()?.to_string(),
                a["browser_download_url"].as_str()?.to_string(),
            ))
        })
        .find(|(name, _)| name.ends_with("zipapp.tar"))
}

/// Download and unpack the latest umu-launcher zipapp. Returns the `umu-run` path.
pub async fn install() -> Result<PathBuf, String> {
    let dir = managed_dir().ok_or("home directory not found")?;
    let client = reqwest::Client::builder()
        .user_agent(crate::USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let release: serde_json::Value = client
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("umu-launcher releases: {e}"))?
        .json()
        .await
        .map_err(|e| format!("umu-launcher releases: {e}"))?;
    let (name, url) =
        pick_asset(&release).ok_or("umu-launcher: no zipapp in the latest release")?;
    let bytes = client
        .get(&url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("{name}: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("{name}: {e}"))?;
    let tmp = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    tar::Archive::new(std::io::Cursor::new(bytes.to_vec()))
        .unpack(&tmp)
        .map_err(|e| format!("cannot unpack {name}: {e}"))?;
    let run = find_file(&tmp, "umu-run", 4).ok_or("umu-run missing in the zipapp")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = run;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&tmp, &dir).map_err(|e| e.to_string())?;
    find_file(&dir, "umu-run", 4).ok_or_else(|| "umu-run missing after install".into())
}

/// `umu-run`, downloading it first if needed (blocking; for worker threads).
pub fn ensure_blocking() -> Result<PathBuf, String> {
    if let Some(p) = find() {
        return Ok(p);
    }
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle.block_on(install()),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(install()),
    }
}

/// Is a Proton build for umu-run already on disk? (UMU-Proton is fetched by
/// umu itself on the first run, which takes a few minutes.)
pub fn proton_ready() -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return true;
    };
    [
        home.join(".local/share/Steam/compatibilitytools.d"),
        home.join(".steam/root/compatibilitytools.d"),
        home.join(".local/share/umu/compatibilitytools"),
        home.join(".local/share/umu"),
    ]
    .iter()
    .any(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.contains("proton") && e.path().is_dir()
            })
        })
    })
}

/// Does launching with this runtime go through umu-run (Linux, Proton)?
pub fn needed_for(runtime: &str, executable: &str) -> bool {
    cfg!(target_os = "linux")
        && !matches!(runtime, "wine" | "native")
        && executable.to_ascii_lowercase().ends_with(".exe")
}

/// Is this machine running SteamOS (Steam Deck, Legion Go S, …)?
pub fn is_steamos() -> bool {
    std::fs::read_to_string("/etc/os-release")
        .map(|s| os_release_is_steamos(&s))
        .unwrap_or(false)
}

/// Gaming-focused Linux on a handheld/console setup: SteamOS, CachyOS
/// (incl. its Handheld Edition), Bazzite, ChimeraOS, Nobara.
pub fn gaming_distro() -> Option<&'static str> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    gaming_distro_from(&text)
}

pub fn gaming_distro_from(text: &str) -> Option<&'static str> {
    let id = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(|v| v.trim_matches('"').to_ascii_lowercase())
            .unwrap_or_default()
    };
    let ids = format!("{} {}", id("ID="), id("ID_LIKE="));
    let words: Vec<&str> = ids.split_whitespace().collect();
    [
        ("steamos", "SteamOS"),
        ("cachyos", "CachyOS"),
        ("bazzite", "Bazzite"),
        ("chimeraos", "ChimeraOS"),
        ("nobara", "Nobara"),
    ]
    .into_iter()
    .find(|(k, _)| words.contains(k))
    .map(|(_, name)| name)
}

pub fn os_release_is_steamos(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim();
        (l.starts_with("ID=") || l.starts_with("ID_LIKE="))
            && l.split('=')
                .nth(1)
                .is_some_and(|v| v.trim_matches('"').split(' ').any(|x| x == "steamos"))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_zipapp_and_detects_steamos() {
        let rel: serde_json::Value = serde_json::from_str(
            r#"{"assets":[{"name":"umu-launcher-1.2.9.tar.gz","browser_download_url":"https://x/a"},
                          {"name":"umu-launcher-1.2.9-zipapp.tar","browser_download_url":"https://x/b"}]}"#,
        )
        .unwrap();
        assert_eq!(super::pick_asset(&rel).unwrap().1, "https://x/b");
        assert!(super::os_release_is_steamos(
            "NAME=\"SteamOS\"\nID=steamos\nID_LIKE=arch\n"
        ));
        assert!(!super::os_release_is_steamos("ID=ubuntu\nID_LIKE=debian\n"));
        assert_eq!(
            super::gaming_distro_from("NAME=\"CachyOS Linux\"\nID=cachyos\nID_LIKE=arch\n"),
            Some("CachyOS")
        );
        assert_eq!(
            super::gaming_distro_from("ID=steamos\nID_LIKE=arch\n"),
            Some("SteamOS")
        );
        assert_eq!(super::gaming_distro_from("ID=arch\n"), None);
    }
}

/// Real-server check: `cargo test -- --ignored live_`.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_umu_zipapp() {
        let home = std::env::temp_dir().join(format!("gachahub-umu-{}", std::process::id()));
        std::env::set_var("HOME", &home);
        let run = super::install().await.unwrap();
        println!("LIVE umu: installed {}", run.display());
        let out = std::process::Command::new(&run)
            .arg("--version")
            .output()
            .unwrap();
        println!("LIVE umu: {}", String::from_utf8_lossy(&out.stdout).trim());
        assert!(out.status.success());
        let _ = std::fs::remove_dir_all(&home);
    }
}

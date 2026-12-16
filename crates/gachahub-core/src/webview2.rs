//! Microsoft Edge WebView2 inside a Wine/Proton prefix (Linux).
//!
//! Some launchers and login SDKs render their windows with WebView2 –
//! GIRLS' FRONTLINE 2 (Haoplay build, login) and the Silver Palace launcher.
//! On Linux GachaHub installs Microsoft's official WebView2 runtime into the
//! game's prefix once, before the first start, and remembers it with a marker.

use std::path::{Path, PathBuf};

/// Microsoft's official evergreen *standalone* x64 installer (no network needed while installing).
const INSTALLER_URL: &str = "https://go.microsoft.com/fwlink/?linkid=2124701";
const MARKER: &str = ".gachahub-webview2";

/// Does this game (and edition) need WebView2 in its prefix?
pub fn needed(game_id: &str, edition: Option<&str>) -> bool {
    match game_id {
        "silverpalace" => true,
        "gfl2" => edition == Some("haoplay"),
        _ => false,
    }
}

pub fn installed(prefix: &Path) -> bool {
    prefix.join(MARKER).is_file()
        || prefix
            .join("drive_c/Program Files (x86)/Microsoft/EdgeWebView/Application")
            .is_dir()
}

pub fn mark_installed(prefix: &Path) {
    let _ = std::fs::create_dir_all(prefix);
    let _ = std::fs::write(prefix.join(MARKER), "installed by GachaHub\n");
}

fn cache_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".cache/gachahub/installers/MicrosoftEdgeWebView2RuntimeInstallerX64.exe"),
    )
}

async fn download(path: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent(crate::USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(INSTALLER_URL)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("WebView2 download: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("WebView2 download: {e}"))?;
    if bytes.len() < 10_000_000 || !bytes.starts_with(b"MZ") {
        return Err("WebView2 download: unexpected file".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// The installer on disk, downloading it first if needed (blocking).
pub fn installer_blocking() -> Result<PathBuf, String> {
    let path = cache_path().ok_or("home directory not found")?;
    if path.is_file() {
        return Ok(path);
    }
    match tokio::runtime::Handle::try_current() {
        Ok(h) => h.block_on(download(&path))?,
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(download(&path))?,
    }
    Ok(path)
}

/// Arguments for a silent, unattended install.
pub fn install_args() -> Vec<String> {
    vec!["/silent".into(), "/install".into()]
}

#[cfg(test)]
mod tests {
    #[test]
    fn needs_and_marker() {
        assert!(super::needed("silverpalace", None));
        assert!(super::needed("gfl2", Some("haoplay")));
        assert!(!super::needed("gfl2", Some("darkwinter")));
        assert!(!super::needed("genshin", None));
        let p = std::env::temp_dir().join(format!("gachahub-wv2-{}", std::process::id()));
        assert!(!super::installed(&p));
        super::mark_installed(&p);
        assert!(super::installed(&p));
        let _ = std::fs::remove_dir_all(&p);
    }
}

/// Real-server check: the official link serves the installer.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_webview2_installer() {
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap();
        let resp = client.head(super::INSTALLER_URL).send().await.unwrap();
        println!(
            "LIVE webview2: HTTP {} {} {:?}",
            resp.status(),
            resp.url(),
            resp.headers().get(reqwest::header::CONTENT_LENGTH)
        );
        assert!(resp.status().is_success());
    }
}

//! 7-Zip for unpacking installers and archives.
//!
//! Uses a system 7-Zip (`7zz`, `7z`, `7za`, or `Program Files\7-Zip` on Windows)
//! and otherwise downloads the official stand-alone Linux build (`7zz`) from
//! 7-zip.org into `~/.local/share/gachahub/tools/7zip/` – SteamOS has no 7-Zip.

use std::path::{Path, PathBuf};

/// Official download page – names the current Linux build (`a/7z2606-linux-x64.tar.xz`).
const DOWNLOAD_PAGE: &str = "https://www.7-zip.org/download.html";
/// Official 7-Zip releases on GitHub (fallback when the page cannot be read).
const GITHUB_LATEST: &str = "https://api.github.com/repos/ip7z/7zip/releases/latest";

/// `a/7zNNNN-linux-x64.tar.xz` links in the download page, newest (highest) first.
pub fn linux_links(html: &str) -> Vec<String> {
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("-linux-x64.tar.xz") {
        let before = &rest[..i];
        let start = before.rfind("7z").unwrap_or(i);
        let ver = &before[start + 2..];
        if !ver.is_empty() && ver.len() <= 5 && ver.chars().all(|c| c.is_ascii_digit()) {
            let name = format!("7z{ver}-linux-x64.tar.xz");
            if !found.iter().any(|(_, n)| *n == name) {
                found.push((ver.parse().unwrap_or(0), name));
            }
        }
        rest = &rest[i + 17..];
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .map(|(_, n)| format!("https://www.7-zip.org/a/{n}"))
        .collect()
}

/// Current Linux build URLs: from the download page, then from GitHub releases.
async fn linux_build_urls(client: &reqwest::Client) -> Vec<String> {
    let mut urls = Vec::new();
    if let Ok(r) = client
        .get(DOWNLOAD_PAGE)
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        if let Ok(html) = r.text().await {
            urls.extend(linux_links(&html));
        }
    }
    if let Ok(r) = client
        .get(GITHUB_LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        if let Ok(v) = r.json::<serde_json::Value>().await {
            for a in v["assets"].as_array().into_iter().flatten() {
                let name = a["name"].as_str().unwrap_or("");
                if name.ends_with("-linux-x64.tar.xz") {
                    if let Some(u) = a["browser_download_url"].as_str() {
                        urls.push(u.to_string());
                    }
                }
            }
        }
    }
    urls
}

/// Official stand-alone console 7-Zip for Windows (extracts `.7z`).
const WINDOWS_7ZR: &str = "https://www.7-zip.org/a/7zr.exe";

fn managed() -> Option<PathBuf> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(local).join("gachahub/tools/7zip/7zr.exe"))
    } else {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".local/share/gachahub/tools/7zip/7zz"))
    }
}

async fn download_windows() -> Result<String, String> {
    let target = managed().ok_or("LOCALAPPDATA not set")?;
    let client = reqwest::Client::builder()
        .user_agent(crate::USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(WINDOWS_7ZR)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("7-Zip download: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("7-Zip download: {e}"))?;
    if bytes.len() < 100_000 || !bytes.starts_with(b"MZ") {
        return Err("7-Zip download: unexpected file".into());
    }
    let dir = target.parent().ok_or("bad tools path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = target.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().into_owned())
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
    let mut last = String::from("no 7-Zip build found on 7-zip.org or GitHub");
    let mut bytes = None;
    for url in linux_build_urls(&client).await {
        match client
            .get(&url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
        {
            Ok(r) => match r.bytes().await {
                Ok(b) => {
                    bytes = Some(b);
                    break;
                }
                Err(e) => last = format!("{url}: {e}"),
            },
            Err(e) => last = format!("{url}: {e}"),
        }
    }
    let bytes = bytes.ok_or_else(|| format!("7-Zip download: {last}"))?;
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
    let fetch = async {
        if cfg!(windows) {
            download_windows().await
        } else if cfg!(target_os = "linux") {
            download_linux().await
        } else {
            Err("7-Zip was not found – please install it from 7-zip.org".to_string())
        }
    };
    match tokio::runtime::Handle::try_current() {
        Ok(h) => h.block_on(fetch),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?
            .block_on(fetch),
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

#[cfg(test)]
mod tests {
    #[test]
    fn finds_current_linux_build() {
        let html = r#"<a href="a/7z2606-x64.exe">x</a> <A href="a/7z2606-linux-x64.tar.xz">Download</A>
            <a href="a/7z2409-linux-x64.tar.xz">old</a> <a href="a/7z2606-linux-arm64.tar.xz">arm</a>"#;
        assert_eq!(
            super::linux_links(html),
            vec![
                "https://www.7-zip.org/a/7z2606-linux-x64.tar.xz".to_string(),
                "https://www.7-zip.org/a/7z2409-linux-x64.tar.xz".to_string()
            ]
        );
    }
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

//! Reverse: 1999 (Bluepoch global PC) – direct download.
//!
//! The publisher's update service answers two POST requests (JSON):
//! `/version` → `latestVersion`, and `/resource` → a full package (and, for an
//! installed older version, a smaller diff package). A package is a list of
//! standalone `.7z` archives whose file names carry size and MD5
//! (`…size_<bytes>_md5_<hex>_<n>.7z`). GachaHub downloads them (resumable, MD5
//! checked) and extracts them over the install folder with 7-Zip.
//!
//! Reference: the open-source launcher Nadare (endpoint, request signature).

use crate::providers::PackageFile;
use serde_json::{json, Value};

const API: &str = "https://hotupdate-hw.sl916.com/diff-update";
const PRIMARY_HOST: &str = "download.bluepoch.com";
const BACKUP_HOST: &str = "download-bak.bluepoch.com";
/// Environment 4 = live, 3 = test.
const ENV: u32 = 4;
pub const EXE: &str = "reverse1999.exe";

pub fn supports(game_id: &str) -> bool {
    game_id == "reverse1999"
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub version: String,
    /// Archives to download and extract in order.
    pub packages: Vec<PackageFile>,
    /// Installed size after extraction.
    pub installed_size: u64,
    /// Diff package on top of an installed version (no file deletions).
    pub is_diff: bool,
}

fn valid_version(v: &str) -> bool {
    v.contains('.')
        && v.split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// The launcher signs each request with md5 of its fixed parameters.
fn body(current: &str, target: Option<&str>) -> Value {
    let sign = format!(
        "{:x}",
        md5::compute(format!("60001_2_{ENV}_200_6001_{current}"))
    );
    let mut b = json!({
        "gameId": "60001",
        "osType": 2,
        "envType": ENV,
        "channelId": 200,
        "subChannelId": "6001",
        "currentVersion": current,
        "sign": sign,
    });
    if let Some(t) = target {
        b["targetVersion"] = json!(t);
    }
    b
}

async fn post(client: &reqwest::Client, endpoint: &str, payload: &Value) -> Result<Value, String> {
    let doc: Value = client
        .post(format!("{API}{endpoint}"))
        .header("lang", "en")
        .json(payload)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Reverse: 1999 update service: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Reverse: 1999 update service: {e}"))?;
    if doc["code"].as_i64() != Some(200) {
        return Err(format!(
            "Reverse: 1999 update service answered {}",
            doc["code"]
        ));
    }
    Ok(doc["data"].clone())
}

pub async fn latest_version(client: &reqwest::Client) -> Result<String, String> {
    let data = post(client, "/version", &body("", None)).await?;
    data["latestVersion"]
        .as_str()
        .filter(|v| valid_version(v))
        .map(str::to_string)
        .ok_or_else(|| "Reverse: 1999: invalid latest version".into())
}

/// `(size, md5)` from an archive URL like `…size_123_md5_<hex>_0.7z`.
pub fn archive_meta(url: &str) -> Option<(u64, String)> {
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?;
    let rest = name
        .strip_prefix("size_")
        .or_else(|| name.split("size_").nth(1))?;
    let (size, rest) = rest.split_once("_md5_")?;
    let md5 = rest.get(..32)?.to_ascii_lowercase();
    let size: u64 = size.parse().ok()?;
    (md5.chars().all(|c| c.is_ascii_hexdigit()) && name.ends_with(".7z")).then_some((size, md5))
}

fn allowed(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|r| r.split('/').next())
        .is_some_and(|host| host == PRIMARY_HOST || host == BACKUP_HOST)
}

/// Parse a `/resource` answer into the archives to fetch.
pub fn parse_resource(
    data: &Value,
    version: &str,
    installed: bool,
) -> Result<Option<Plan>, String> {
    if data.is_null() {
        return Ok(None); // already on the latest version
    }
    let (package, is_diff) = match data
        .get("diffPackage")
        .filter(|p| installed && p.is_object())
    {
        Some(p) => (p, true),
        None => (
            data.get("fullPackage")
                .ok_or("Reverse: 1999: no package offered")?,
            false,
        ),
    };
    let urls = package["packageUrls"]
        .as_array()
        .filter(|u| !u.is_empty())
        .ok_or("Reverse: 1999: no package URLs")?;
    let mut packages = Vec::new();
    for (i, u) in urls.iter().enumerate() {
        let url = u
            .as_str()
            .filter(|u| allowed(u))
            .ok_or("Reverse: 1999: refused package URL")?;
        let (size, md5) = archive_meta(url)
            .ok_or("Reverse: 1999: archive size/MD5 missing from the file name")?;
        packages.push(PackageFile {
            url: url.to_string(),
            destination: format!("{}package-{i:02}.7z", if is_diff { "update-" } else { "" }),
            size,
            hash: Some(md5),
        });
    }
    Ok(Some(Plan {
        version: version.to_string(),
        packages,
        installed_size: package["packageRealSize"].as_u64().unwrap_or(0),
        is_diff,
    }))
}

/// Move a package URL to the backup host when the primary does not answer.
async fn pick_host(client: &reqwest::Client, plan: &mut Plan) {
    let Some(first) = plan.packages.first() else {
        return;
    };
    let ok = client
        .head(&first.url)
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);
    if ok {
        return;
    }
    for p in &mut plan.packages {
        p.url = p.url.replace(PRIMARY_HOST, BACKUP_HOST);
    }
}

/// The package to install now. `installed` = version of an existing install
/// (diff package, extracted over it). `None` = nothing to do.
pub async fn fetch_plan(
    client: &reqwest::Client,
    installed: Option<&str>,
) -> Result<Option<Plan>, String> {
    let version = latest_version(client).await?;
    let current = installed.filter(|v| valid_version(v));
    if current == Some(version.as_str()) {
        return Ok(None);
    }
    let data = post(
        client,
        "/resource",
        &body(current.unwrap_or(""), Some(&version)),
    )
    .await?;
    let mut plan = parse_resource(&data, &version, current.is_some())?;
    if let Some(p) = plan.as_mut() {
        pick_host(client, p).await;
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_packages() {
        let data = json!({"fullPackage": {"packageSize": 3, "packageRealSize": 9000, "packageUrls": [
            "https://download.bluepoch.com/x/y/size_1500_md5_0123456789abcdef0123456789abcdef_0.7z",
            "https://download.bluepoch.com/x/y/size_1500_md5_FEDCBA9876543210FEDCBA9876543210_1.7z"]},
            "diffPackage": {"packageRealSize": 10, "packageUrls": [
            "https://download.bluepoch.com/d/size_5_md5_0123456789abcdef0123456789abcdef_0.7z"]}});
        let full = parse_resource(&data, "3.1.0", false).unwrap().unwrap();
        assert!(!full.is_diff);
        assert_eq!(full.packages.len(), 2);
        assert_eq!(
            full.packages[1].hash.as_deref(),
            Some("fedcba9876543210fedcba9876543210")
        );
        assert_eq!(full.packages[1].size, 1500);
        assert_eq!(full.installed_size, 9000);
        let diff = parse_resource(&data, "3.1.0", true).unwrap().unwrap();
        assert!(diff.is_diff);
        assert_eq!(diff.packages[0].destination, "update-package-00.7z");
        assert!(parse_resource(&Value::Null, "3.1.0", true)
            .unwrap()
            .is_none());
        let evil = json!({"fullPackage": {"packageUrls": ["https://evil.example/size_1_md5_0123456789abcdef0123456789abcdef_0.7z"]}});
        assert!(parse_resource(&evil, "1.0", false).is_err());
        assert_eq!(
            archive_meta("https://h/a/b/size_77_md5_0123456789abcdef0123456789abcdef_3.7z?x=1")
                .unwrap()
                .0,
            77
        );
        assert!(archive_meta("https://h/a/readme.txt").is_none());
    }

    #[test]
    fn request_is_signed() {
        let b = body("", None);
        assert_eq!(
            b["sign"],
            format!("{:x}", md5::compute("60001_2_4_200_6001_"))
        );
        assert_eq!(body("1.2.3", Some("1.3.0"))["targetVersion"], "1.3.0");
    }
}

/// Real-server check: `cargo test -- --ignored live_`.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_reverse1999() {
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap();
        let v = super::latest_version(&client).await.unwrap();
        println!("LIVE reverse1999: latest version {v}");
        let plan = super::fetch_plan(&client, None)
            .await
            .unwrap()
            .expect("a full package");
        let total: u64 = plan.packages.iter().map(|p| p.size).sum();
        println!(
            "LIVE reverse1999: {} archives, {:.1} GB download, {:.1} GB installed, first {}",
            plan.packages.len(),
            total as f64 / 1e9,
            plan.installed_size as f64 / 1e9,
            plan.packages[0].url
        );
        // the first archive answers a Range request with the right size
        let p = &plan.packages[0];
        let head = client.head(&p.url).send().await.unwrap();
        println!(
            "LIVE reverse1999: HEAD {} len {:?}",
            head.status(),
            head.headers().get("content-length")
        );
        assert!(head.status().is_success());
        let len: u64 = head
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .unwrap_or(0);
        assert_eq!(
            len, p.size,
            "archive size in the file name matches the server"
        );
        let r = client
            .get(&p.url)
            .header("Range", "bytes=0-1023")
            .send()
            .await
            .unwrap();
        println!("LIVE reverse1999: range probe HTTP {}", r.status());
        assert_eq!(r.status().as_u16(), 206);
        let magic = r.bytes().await.unwrap();
        assert_eq!(&magic[..6], b"7z\xBC\xAF\x27\x1C", "a 7z archive");
        println!("LIVE reverse1999: 7z signature OK");
    }
}

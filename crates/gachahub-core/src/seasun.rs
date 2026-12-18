//! Snowbreak: Containment Zone (Seasun, global PC client) – direct download.
//!
//! Seasun publishes one public `manifest.json` per release line ("branch"):
//! `{version, pathOffset, paks: [{name, hash (MD5), sizeInBytes}]}`. Every file
//! is stored under `<branch>/PC/updates/<pathOffset>/<md5>`. The CDN's bucket
//! listing names all branch folders; GachaHub reads the first bytes of each
//! branch's manifest and takes the highest version, so a new release line
//! needs no GachaHub update. A built-in branch is the fallback.
//!
//! Reference: the open-source launcher Nadare (endpoints and format).

use crate::kuro::KuroFile;
use serde_json::Value;

const CDN: &str = "https://snowbreak-dl.amazingseasuncdn.com/";
/// Newest known release line; only used when the CDN listing cannot be read.
const FALLBACK_BRANCHES: &[&str] = &["c34e2650e07e397c7e55e46b3266572c"];
/// Relative path of the game binary.
pub const EXE: &str = "Game/Binaries/Win64/Game.exe";
/// Seasun's CDN limits each connection (~1.6 MB/s) – many parallel files are needed.
pub const MIN_PARALLEL: usize = 24;

pub fn supports(game_id: &str) -> bool {
    game_id == "snowbreak"
}

fn is_branch(s: &str) -> bool {
    s.len() == 32
        && s.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn base_of(branch: &str) -> String {
    format!("{CDN}{branch}/PC/updates/")
}

/// Branch folders from the S3-style bucket listing (`<Prefix>…/</Prefix>`).
pub fn parse_listing(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<Prefix>") {
        rest = &rest[i + 8..];
        let Some(end) = rest.find("</Prefix>") else {
            break;
        };
        let name = rest[..end].trim().trim_end_matches('/');
        if is_branch(name) && !out.iter().any(|b| b == name) {
            out.push(name.to_string());
        }
        rest = &rest[end..];
    }
    out
}

/// `"version":"3.6.0.186"` from the start of a manifest.
pub fn version_in(head: &str) -> Option<String> {
    let i = head.find("\"version\"")?;
    let rest = &head[i + 9..];
    let start = rest.find('"')? + 1;
    let end = rest[start..].find('"')? + start;
    Some(rest[start..end].to_string()).filter(|v| !v.is_empty())
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

#[derive(Debug, Clone)]
pub struct Build {
    pub version: String,
    pub files: Vec<KuroFile>,
}

pub fn parse_manifest(doc: &Value, base: &str) -> Result<Build, String> {
    let version = doc
        .get("version")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .ok_or("Snowbreak manifest: version missing")?
        .to_string();
    let offset = doc
        .get("pathOffset")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_matches('/');
    if offset.split('/').any(|c| c == "..") {
        return Err("Snowbreak manifest: bad pathOffset".into());
    }
    let paks = doc
        .get("paks")
        .and_then(Value::as_array)
        .ok_or("Snowbreak manifest: file list missing")?;
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in paks {
        let name = p
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .replace('\\', "/");
        let name = name.trim_start_matches('/').to_string();
        let md5 = p
            .get("hash")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let size = p.get("sizeInBytes").and_then(Value::as_u64);
        let (Some(size), true) = (
            size,
            md5.len() == 32 && md5.chars().all(|c| c.is_ascii_hexdigit()),
        ) else {
            return Err(format!("Snowbreak manifest: bad entry {name:?}"));
        };
        if name.is_empty() || name.split('/').any(|c| c == "..") {
            return Err(format!("Snowbreak manifest: unsafe path {name:?}"));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let url = if offset.is_empty() {
            format!("{base}{md5}")
        } else {
            format!("{base}{offset}/{md5}")
        };
        files.push(KuroFile {
            dest: name,
            url,
            size,
            md5,
            range: None,
        });
    }
    if !files.iter().any(|f| f.dest.eq_ignore_ascii_case(EXE)) {
        return Err(format!("Snowbreak manifest has no {EXE}"));
    }
    Ok(Build { version, files })
}

async fn get_text(
    client: &reqwest::Client,
    url: &str,
    range: Option<&str>,
) -> Result<String, String> {
    let mut req = client.get(url);
    if let Some(r) = range {
        req = req.header(reqwest::header::RANGE, r);
    }
    req.send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("{url}: {e}"))?
        .text()
        .await
        .map_err(|e| format!("{url}: {e}"))
}

/// Branch with the newest manifest (from the CDN listing; fallback list otherwise).
async fn newest_branch(client: &reqwest::Client) -> Vec<String> {
    let mut found: Vec<(Vec<u64>, String)> = Vec::new();
    if let Ok(xml) = get_text(
        client,
        &format!("{CDN}?list-type=2&delimiter=/&max-keys=1000"),
        None,
    )
    .await
    {
        for branch in parse_listing(&xml) {
            let head = get_text(
                client,
                &format!("{}manifest.json", base_of(&branch)),
                Some("bytes=0-511"),
            )
            .await;
            if let Some(v) = head.ok().as_deref().and_then(version_in) {
                found.push((version_key(&v), branch));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut order: Vec<String> = found.into_iter().map(|(_, b)| b).collect();
    for b in FALLBACK_BRANCHES {
        if !order.iter().any(|x| x == b) {
            order.push(b.to_string());
        }
    }
    order
}

pub async fn fetch_build(client: &reqwest::Client) -> Result<Build, String> {
    let mut errors = Vec::new();
    for branch in newest_branch(client).await {
        let base = base_of(&branch);
        match get_text(client, &format!("{base}manifest.json"), None).await {
            Ok(text) => {
                let doc: Value =
                    serde_json::from_str(&text).map_err(|e| format!("Snowbreak manifest: {e}"))?;
                return parse_manifest(&doc, &base);
            }
            Err(e) => errors.push(e),
        }
    }
    Err(format!(
        "Snowbreak: no release line answered ({})",
        errors.join("; ")
    ))
}

pub async fn latest_version(client: &reqwest::Client) -> Result<String, String> {
    for branch in newest_branch(client).await {
        let head = get_text(
            client,
            &format!("{}manifest.json", base_of(&branch)),
            Some("bytes=0-511"),
        )
        .await;
        if let Some(v) = head.ok().as_deref().and_then(version_in) {
            return Ok(v);
        }
    }
    Err("Snowbreak: version not available".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_listing_version_and_manifest() {
        let xml = r#"<ListBucketResult><CommonPrefixes><Prefix>DLC7/</Prefix></CommonPrefixes>
            <CommonPrefixes><Prefix>c34e2650e07e397c7e55e46b3266572c/</Prefix></CommonPrefixes>
            <CommonPrefixes><Prefix>6e54aa0000000000000000000000beef/</Prefix></CommonPrefixes></ListBucketResult>"#;
        assert_eq!(
            parse_listing(xml),
            vec![
                "c34e2650e07e397c7e55e46b3266572c",
                "6e54aa0000000000000000000000beef"
            ]
        );
        assert_eq!(
            version_in(r#"{"version" : "3.6.0.186","paks":["#).as_deref(),
            Some("3.6.0.186")
        );
        assert!(version_key("3.10.0") > version_key("3.9.9"));

        let doc: Value = serde_json::from_str(
            r#"{"version":"3.6.0.186","pathOffset":"res","paks":[
                {"name":"Game/Binaries/Win64/Game.exe","hash":"0123456789ABCDEF0123456789ABCDEF","sizeInBytes":42},
                {"name":"Game/Content/Paks/a.pak","hash":"fedcba9876543210fedcba9876543210","sizeInBytes":7}]}"#,
        )
        .unwrap();
        let b = parse_manifest(&doc, "https://cdn.example/x/PC/updates/").unwrap();
        assert_eq!(b.version, "3.6.0.186");
        assert_eq!(
            b.files[0].url,
            "https://cdn.example/x/PC/updates/res/0123456789abcdef0123456789abcdef"
        );
        assert_eq!(b.files[1].dest, "Game/Content/Paks/a.pak");
        let bad: Value = serde_json::from_str(r#"{"version":"1","paks":[{"name":"../x","hash":"0123456789abcdef0123456789abcdef","sizeInBytes":1}]}"#).unwrap();
        assert!(parse_manifest(&bad, "https://x/").is_err());
    }
}

/// Real-server check: `cargo test -- --ignored live_`.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_snowbreak() {
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap();
        let b = super::fetch_build(&client).await.unwrap();
        let total: u64 = b.files.iter().map(|f| f.size).sum();
        println!(
            "LIVE snowbreak: version {} – {} files, {:.1} GB",
            b.version,
            b.files.len(),
            total as f64 / 1e9
        );
        let f = b
            .files
            .iter()
            .filter(|f| f.size > 0)
            .min_by_key(|f| f.size)
            .unwrap();
        let body = client
            .get(&f.url)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(
            format!("{:x}", md5::compute(&body)),
            f.md5,
            "md5 of {}",
            f.dest
        );
        println!(
            "LIVE snowbreak: sample {} ({} bytes) md5 OK",
            f.dest,
            body.len()
        );
    }
    /// Which files of the manifest does the CDN refuse? (one 403 stopped a full install at 92 %)
    #[tokio::test]
    #[ignore]
    async fn live_snowbreak_all_files_reachable() {
        use futures::stream::{self, StreamExt};
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap();
        let b = super::fetch_build(&client).await.unwrap();
        let bad: Vec<String> = stream::iter(b.files.iter().filter(|f| f.size > 0).cloned())
            .map(|f| {
                let client = client.clone();
                async move {
                    let r = client
                        .get(&f.url)
                        .header("Range", "bytes=0-0")
                        .send()
                        .await;
                    match r {
                        Ok(r) if r.status().is_success() => None,
                        Ok(r) => Some(format!("{} -> HTTP {} ({} bytes)", f.dest, r.status(), f.size)),
                        Err(e) => Some(format!("{} -> {e}", f.dest)),
                    }
                }
            })
            .buffer_unordered(16)
            .filter_map(|x| async move { x })
            .collect()
            .await;
        println!("LIVE snowbreak: {} of {} files unreachable", bad.len(), b.files.len());
        for l in bad.iter().take(30) {
            println!("LIVE snowbreak BAD: {l}");
        }
        // GachaHub only skips refused `Patch_*.pak` files: any other refused file must fail this test
        let refused: Vec<_> = b
            .files
            .iter()
            .filter(|f| bad.iter().any(|l| l.starts_with(&format!("{} -> ", f.dest))))
            .collect();
        for f in &refused {
            assert!(
                crate::download_manager::refusable(&f.dest),
                "refused file that GachaHub cannot skip: {}",
                f.dest
            );
        }
        // probe alternative locations for the refused files
        for f in &refused {
            let md5 = &f.md5;
            let root = f.url.rsplit_once('/').map(|x| x.0).unwrap_or("").to_string();
            let parent = root.rsplit_once('/').map(|x| x.0).unwrap_or("").to_string();
            let name = f.dest.rsplit('/').next().unwrap_or("");
            for u in [
                format!("{root}/{}", md5.to_ascii_uppercase()),
                format!("{parent}/{md5}"),
                format!("{root}/{md5}.pak"),
                format!("{root}/{name}"),
                format!("{parent}/{name}"),
                format!("{}{md5}", super::base_of("c34e2650e07e397c7e55e46b3266572c")),
            ] {
                let r = client.get(&u).header("Range", "bytes=0-0").send().await;
                println!(
                    "LIVE snowbreak PROBE {u} -> {}",
                    r.map(|r| r.status().to_string()).unwrap_or_else(|e| e.to_string())
                );
            }
        }
    }
}

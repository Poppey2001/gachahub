//! Perfect World "Patcher" distribution: Neverness to Everness (NTE) and
//! Tower of Fantasy (ToF).
//!
//! Each version publishes `Version/Windows/version/<ver>/ResList.bin.zip`. The
//! zip holds `ResList.bin`, a `PatcherXML0` container: 12-byte magic, little-endian
//! u32 length of the XML, then AES-128-CBC ciphertext of the zlib-compressed XML.
//! Key = `"<appId>@Patcher"` padded with `0` to 16 bytes, IV = `"PatcherSDK"`
//! padded with `0`. The key material is public (every client derives it).
//!
//! The XML lists
//! - `<Res filename md5 filesize>`: whole files at `<root>/Res/<md5[0]>/<md5>.<size>`,
//! - `<Package><Pak md5 filesize><Entry name offset size md5>`: files stored as
//!   slices of a larger "pak" object (HTTP Range).
//!
//! Reference for formats and endpoints: the open-source launcher Nadare.

use crate::kuro::KuroFile;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use std::collections::HashSet;
use std::io::Read;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

const MAGIC: &[u8; 12] = b"PatcherXML0\0";
const MAX_XML: usize = 64 * 1024 * 1024;
const MAX_MEMBER: u64 = 16 * 1024 * 1024;

pub const NTE_ENTRY_CONFIG: &str =
    "https://ntecdn1.perfectworld.com/clientRes/publish_PC/Version/Windows/config.xml";
pub const NTE_EXE: &str = "Client/WindowsNoEditor/HT/Binaries/Win64/HTGame.exe";

pub const TOF_ROOTS: &[&str] = &[
    "https://htkrydpatch1.wmupd.com/clientRes/OBPC_2_5",
    "https://htkrydpatch2.wmupd.com/clientRes/OBPC_2_5",
];
pub const TOF_APP_ID: &str = "1000129";
pub const TOF_EXE: &str = "Client/WindowsNoEditor/Hotta/Binaries/Win64/QRSL.exe";

pub fn supports(game_id: &str) -> bool {
    matches!(game_id, "nte" | "tof")
}

#[derive(Debug, Clone)]
pub struct Build {
    pub version: String,
    pub files: Vec<KuroFile>,
}

/// Decrypt and inflate a `PatcherXML0` container to its XML text.
pub fn decode_container(data: &[u8], app_id: &str) -> Result<String, String> {
    if data.len() < 32 || &data[..12] != MAGIC {
        return Err("not a PatcherXML0 container".into());
    }
    let stored = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    if stored == 0 || stored > MAX_XML {
        return Err("PatcherXML0 declares an invalid XML size".into());
    }
    let body = &data[16..];
    if body.is_empty() || body.len() % 16 != 0 {
        return Err("PatcherXML0 ciphertext has an invalid length".into());
    }
    let mut key = format!("{app_id}@Patcher").into_bytes();
    key.resize(16, b'0');
    let mut iv = b"PatcherSDK".to_vec();
    iv.resize(16, b'0');
    let plain = Aes128CbcDec::new_from_slices(&key[..16], &iv)
        .map_err(|e| e.to_string())?
        .decrypt_padded_vec_mut::<Pkcs7>(body)
        .map_err(|_| "PatcherXML0: bad padding (wrong key?)".to_string())?;
    let mut xml = Vec::with_capacity(stored);
    flate2::read::ZlibDecoder::new(&plain[..])
        .take(stored as u64 + 1)
        .read_to_end(&mut xml)
        .map_err(|e| format!("PatcherXML0: cannot inflate: {e}"))?;
    if xml.len() != stored {
        return Err("PatcherXML0: length does not match its header".into());
    }
    String::from_utf8(xml).map_err(|_| "PatcherXML0: XML is not UTF-8".into())
}

/// `ResList.bin` from the version zip.
pub fn resbin_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|e| format!("ResList.bin.zip: {e}"))?;
    let file = zip
        .by_name("ResList.bin")
        .map_err(|_| "ResList.bin.zip has no ResList.bin".to_string())?;
    if file.size() > MAX_MEMBER {
        return Err("ResList.bin is too large".into());
    }
    let mut out = Vec::new();
    file.take(MAX_MEMBER + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn md5_ok(s: &str) -> bool {
    s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn safe(name: &str) -> Option<String> {
    let n = name.replace('\\', "/");
    let n = n.trim_start_matches('/').to_string();
    (!n.is_empty() && !n.split('/').any(|c| c == ".." || c.is_empty()) && !n.contains(':'))
        .then_some(n)
}

/// Build the file list from a decoded ResList. `root` is the CDN folder of the branch.
pub fn parse_reslist(xml: &str, root: &str) -> Result<Vec<KuroFile>, String> {
    if !root.starts_with("https://") && !root.starts_with("http://127.0.0.1") {
        return Err(format!("refusing a non-https root: {root}"));
    }
    if xml.contains("<!DOCTYPE") || xml.contains("<!ENTITY") {
        return Err("refusing a ResList with entity declarations".into());
    }
    let doc =
        roxmltree::Document::parse(xml).map_err(|e| format!("ResList is not valid XML: {e}"))?;
    let root_url = root.trim_end_matches('/');
    let top = doc.root_element();
    // files the client writes itself (server lists, launcher config)
    let ignored: HashSet<String> = top
        .children()
        .filter(|n| n.has_tag_name("Ignored"))
        .flat_map(|n| n.children().filter(|c| c.has_tag_name("Item")))
        .filter_map(|c| c.attribute("name").map(str::to_string))
        .collect();
    let object = |md5: &str, size: u64| format!("{root_url}/Res/{}/{md5}.{size}", &md5[..1]);
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for node in top.children().filter(roxmltree::Node::is_element) {
        match node.tag_name().name() {
            "Res" => {
                let (Some(name), Some(md5), Some(size)) = (
                    node.attribute("filename"),
                    node.attribute("md5"),
                    node.attribute("filesize")
                        .and_then(|s| s.parse::<u64>().ok()),
                ) else {
                    return Err("ResList: incomplete <Res>".into());
                };
                if ignored.contains(name) {
                    continue;
                }
                let md5 = md5.to_ascii_lowercase();
                let path = safe(name).ok_or_else(|| format!("ResList: unsafe path {name:?}"))?;
                if !md5_ok(&md5) {
                    return Err(format!("ResList: bad md5 for {path}"));
                }
                if seen.insert(path.to_ascii_lowercase()) {
                    files.push(KuroFile {
                        url: object(&md5, size),
                        dest: path,
                        size,
                        md5,
                        range: None,
                    });
                }
            }
            "Package" => {
                for pak in node.children().filter(|c| c.has_tag_name("Pak")) {
                    let (Some(pmd5), Some(psize)) = (
                        pak.attribute("md5"),
                        pak.attribute("filesize")
                            .and_then(|s| s.parse::<u64>().ok()),
                    ) else {
                        return Err("ResList: incomplete <Pak>".into());
                    };
                    let pmd5 = pmd5.to_ascii_lowercase();
                    if !md5_ok(&pmd5) {
                        return Err("ResList: bad pak md5".into());
                    }
                    let url = object(&pmd5, psize);
                    for entry in pak.children().filter(|c| c.has_tag_name("Entry")) {
                        let name = entry.attribute("name").unwrap_or("");
                        if ignored.contains(name) {
                            continue;
                        }
                        let (Some(md5), Some(offset), Some(size)) = (
                            entry.attribute("md5"),
                            entry
                                .attribute("offset")
                                .and_then(|s| s.parse::<u64>().ok()),
                            entry.attribute("size").and_then(|s| s.parse::<u64>().ok()),
                        ) else {
                            return Err("ResList: incomplete <Entry>".into());
                        };
                        let md5 = md5.to_ascii_lowercase();
                        let path =
                            safe(name).ok_or_else(|| format!("ResList: unsafe path {name:?}"))?;
                        if !md5_ok(&md5) || offset.checked_add(size).is_none_or(|end| end > psize) {
                            return Err(format!("ResList: bad entry {path}"));
                        }
                        if seen.insert(path.to_ascii_lowercase()) {
                            files.push(KuroFile {
                                url: url.clone(),
                                dest: path,
                                size,
                                md5,
                                range: Some((offset, size)),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if files.is_empty() {
        return Err("the ResList names no files".into());
    }
    Ok(files)
}

// ------------------------------------------------------------------ network

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("{url}: {e}"))?
        .bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("{url}: {e}"))
}

fn xml_text(doc: &roxmltree::Document, tag: &str) -> Option<String> {
    doc.descendants()
        .find(|n| n.has_tag_name(tag))
        .and_then(|n| n.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Where a branch's version lives and how to read it.
struct Branch {
    roots: Vec<String>,
    app_id: String,
    branch: String,
}

/// `ResConfig` (base64 JSON) of an entry/branch config: hosts, branch and app id.
fn parse_res_config(xml: &str) -> Result<Branch, String> {
    use base64::Engine;
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("config is not XML: {e}"))?;
    let text = xml_text(&doc, "ResConfig").ok_or("config has no ResConfig")?;
    let json = base64::engine::general_purpose::STANDARD
        .decode(text.as_bytes())
        .map_err(|_| "ResConfig is not base64".to_string())?;
    let v: serde_json::Value =
        serde_json::from_slice(&json).map_err(|_| "ResConfig is not JSON".to_string())?;
    let hosts: Vec<String> = v["gameResUrl"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| u.as_str())
        .filter(|u| u.starts_with("https://") || u.starts_with("http://127.0.0.1"))
        .take(4)
        .map(|u| u.trim_end_matches('/').to_string())
        .collect();
    let branch = v["branchName"].as_str().unwrap_or("").to_string();
    let app_id = match &v["appId"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    if hosts.is_empty()
        || branch.is_empty()
        || !branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("ResConfig: missing hosts or branch".into());
    }
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err("ResConfig: invalid appId".into());
    }
    Ok(Branch {
        roots: hosts.iter().map(|h| format!("{h}/{branch}")).collect(),
        app_id,
        branch,
    })
}

/// Resolve `branch` (following hand-overs to newer branches) to its current version.
async fn resolve_branch(
    client: &reqwest::Client,
    mut branch: Branch,
    want_files: bool,
) -> Result<(String, Option<Build>), String> {
    let mut seen = vec![branch.branch.clone()];
    for _ in 0..5 {
        let mut last = String::from("no host answered");
        let mut handed_over: Option<Branch> = None;
        for root in &branch.roots {
            let cfg = match get(client, &format!("{root}/Version/Windows/config.xml")).await {
                Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            let doc =
                roxmltree::Document::parse(&cfg).map_err(|e| format!("branch config: {e}"))?;
            // a live branch's config may name the branch that replaced it
            if doc.descendants().any(|n| n.has_tag_name("ResConfig")) {
                if let Ok(next) = parse_res_config(&cfg) {
                    let prerelease_running = xml_text(&doc, "PreReleaseBranch").as_deref()
                        == Some(next.branch.as_str())
                        && xml_text(&doc, "PreReleaseStatus").as_deref() != Some("end");
                    if next.branch != branch.branch && !prerelease_running {
                        handed_over = Some(next);
                        break;
                    }
                }
            }
            let version = xml_text(&doc, "ResVersion")
                .filter(|v| valid_version(v))
                .ok_or("branch config: invalid ResVersion")?;
            if !want_files {
                return Ok((version, None));
            }
            let zip = match get(
                client,
                &format!("{root}/Version/Windows/version/{version}/ResList.bin.zip"),
            )
            .await
            {
                Ok(z) => z,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            let xml = decode_container(&resbin_from_zip(&zip)?, &branch.app_id)?;
            let files = parse_reslist(&xml, root)?;
            return Ok((version.clone(), Some(Build { version, files })));
        }
        match handed_over {
            Some(next) if !seen.contains(&next.branch) => {
                seen.push(next.branch.clone());
                branch = next;
            }
            Some(_) => return Err("branch configs loop back".into()),
            None => return Err(last),
        }
    }
    Err("branch configs hand on too many times".into())
}

async fn nte_branch(client: &reqwest::Client) -> Result<Branch, String> {
    let entry = get(client, NTE_ENTRY_CONFIG).await?;
    parse_res_config(&String::from_utf8_lossy(&entry))
}

fn tof_branch() -> Branch {
    Branch {
        roots: TOF_ROOTS.iter().map(|s| s.to_string()).collect(),
        app_id: TOF_APP_ID.to_string(),
        branch: "OBPC_2_5".into(),
    }
}

/// Latest version number (cheap: config files only).
pub async fn latest_version(client: &reqwest::Client, game_id: &str) -> Result<String, String> {
    let branch = match game_id {
        "nte" => nte_branch(client).await?,
        "tof" => tof_branch(),
        _ => return Err(format!("{game_id} is not a Perfect World game")),
    };
    resolve_branch(client, branch, false).await.map(|(v, _)| v)
}

/// The full file list of the current version.
pub async fn fetch_build(client: &reqwest::Client, game_id: &str) -> Result<Build, String> {
    let (branch, exe) = match game_id {
        "nte" => (nte_branch(client).await?, NTE_EXE),
        "tof" => (tof_branch(), TOF_EXE),
        _ => return Err(format!("{game_id} is not a Perfect World game")),
    };
    let (_, build) = resolve_branch(client, branch, true).await?;
    let build = build.ok_or("no file list")?;
    if !build.files.iter().any(|f| f.dest.eq_ignore_ascii_case(exe)) {
        return Err(format!("the file list does not contain {exe}"));
    }
    Ok(build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockEncryptMut, KeyIvInit};
    use std::io::Write;

    /// Build a PatcherXML0 container the way the publisher does.
    pub fn container(xml: &str, app_id: &str) -> Vec<u8> {
        type Enc = cbc::Encryptor<aes::Aes128>;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(xml.as_bytes()).unwrap();
        let packed = z.finish().unwrap();
        let mut key = format!("{app_id}@Patcher").into_bytes();
        key.resize(16, b'0');
        let mut iv = b"PatcherSDK".to_vec();
        iv.resize(16, b'0');
        let ct = Enc::new_from_slices(&key[..16], &iv)
            .unwrap()
            .encrypt_padded_vec_mut::<Pkcs7>(&packed);
        let mut out = MAGIC.to_vec();
        out.extend((xml.len() as u32).to_le_bytes());
        out.extend(ct);
        out
    }

    const XML: &str = r#"<ResList>
        <Ignored><Item name="Client/skip.txt"/></Ignored>
        <Res filename="Client/Launcher/a.ini" md5="0123456789ABCDEF0123456789ABCDEF" filesize="12"/>
        <Res filename="Client/skip.txt" md5="0123456789abcdef0123456789abcdef" filesize="1"/>
        <Package>
          <Pak md5="fedcba9876543210fedcba9876543210" filesize="1000">
            <Entry name="Client/Content/a.pak" offset="0" size="400" md5="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"/>
            <Entry name="Client/Content/b.pak" offset="400" size="600" md5="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"/>
          </Pak>
        </Package></ResList>"#;

    #[test]
    fn container_roundtrip_and_reslist() {
        let data = container(XML, "1000129");
        assert_eq!(decode_container(&data, "1000129").unwrap(), XML);
        assert!(decode_container(&data, "999").is_err(), "wrong key");
        let files = parse_reslist(XML, "https://cdn.example/branch/").unwrap();
        assert_eq!(files.len(), 3, "ignored item skipped");
        assert_eq!(
            files[0].url,
            "https://cdn.example/branch/Res/0/0123456789abcdef0123456789abcdef.12"
        );
        assert_eq!(files[2].range, Some((400, 600)));
        assert_eq!(
            files[2].url,
            "https://cdn.example/branch/Res/f/fedcba9876543210fedcba9876543210.1000"
        );
        assert!(
            parse_reslist(
                &XML.replace("offset=\"400\"", "offset=\"900\""),
                "https://x"
            )
            .is_err(),
            "entry past the pak"
        );
        assert!(
            parse_reslist(
                &XML.replace("Client/Content/a.pak", "../a.pak"),
                "https://x"
            )
            .is_err(),
            "path traversal"
        );
    }

    #[test]
    fn res_config_and_versions() {
        use base64::Engine;
        let json = r#"{"gameResUrl":["https://a.example/res/","https://b.example/res"],"branchName":"PC_150","appId":1000129}"#;
        let b64 = base64::engine::general_purpose::STANDARD.encode(json);
        let xml = format!("<Config><ResConfig>{b64}</ResConfig></Config>");
        let b = parse_res_config(&xml).unwrap();
        assert_eq!(
            b.roots,
            vec![
                "https://a.example/res/PC_150".to_string(),
                "https://b.example/res/PC_150".to_string()
            ]
        );
        assert_eq!(b.app_id, "1000129");
        assert!(valid_version("1.5.0.12") && !valid_version("1..2") && !valid_version("x"));
    }
}

/// Real-server checks: `cargo test -- --ignored live_`.
#[cfg(test)]
mod live {
    async fn check(game: &str, exe: &str) {
        let client = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .build()
            .unwrap();
        println!(
            "LIVE {game}: latest version {}",
            super::latest_version(&client, game).await.unwrap()
        );
        let b = super::fetch_build(&client, game).await.unwrap();
        let total: u64 = b.files.iter().map(|f| f.size).sum();
        let ranged = b.files.iter().filter(|f| f.range.is_some()).count();
        println!(
            "LIVE {game}: version {} – {} files ({ranged} in paks), {:.1} GB",
            b.version,
            b.files.len(),
            total as f64 / 1e9
        );
        let e = b
            .files
            .iter()
            .find(|f| f.dest.eq_ignore_ascii_case(exe))
            .expect("exe listed");
        println!(
            "LIVE {game}: exe {} size {} range {:?} url {}",
            e.dest, e.size, e.range, e.url
        );
        // one small file, fetched the way the downloader does (Range for pak entries), md5 checked
        let f = b
            .files
            .iter()
            .filter(|f| f.size > 0)
            .min_by_key(|f| f.size)
            .unwrap();
        let mut req = client.get(&f.url);
        if let Some((o, l)) = f.range {
            req = req.header("Range", format!("bytes={}-{}", o, o + l - 1));
        }
        let resp = req.send().await.unwrap();
        println!("LIVE {game}: sample {} HTTP {}", f.dest, resp.status());
        let body = resp.error_for_status().unwrap().bytes().await.unwrap();
        assert_eq!(
            format!("{:x}", md5::compute(&body)),
            f.md5,
            "md5 of {}",
            f.dest
        );
        println!(
            "LIVE {game}: sample {} ({} bytes, ranged={}) md5 OK",
            f.dest,
            body.len(),
            f.range.is_some()
        );
        // the biggest ranged entry answers a Range request
        if let Some(r) = b
            .files
            .iter()
            .filter(|f| f.range.is_some())
            .max_by_key(|f| f.size)
        {
            let (o, l) = r.range.unwrap();
            let resp = client
                .get(&r.url)
                .header("Range", format!("bytes={}-{}", o, o + 1023.min(l - 1)))
                .send()
                .await
                .unwrap();
            println!(
                "LIVE {game}: big entry {} ({} bytes) range probe HTTP {}",
                r.dest,
                r.size,
                resp.status()
            );
            assert_eq!(resp.status().as_u16(), 206);
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_nte() {
        check("nte", super::NTE_EXE).await;
    }

    #[tokio::test]
    #[ignore]
    async fn live_tof() {
        check("tof", super::TOF_EXE).await;
    }
}

//! Steam integration: find installed Steam games locally and launch them through Steam.
//!
//! Nothing is fetched from the network. Steam's own files are read:
//! `steamapps/libraryfolders.vdf` lists all library folders, and every installed
//! game has a `steamapps/appmanifest_<appid>.acf` with its name and install dir.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub struct SteamApp {
    pub app_id: String,
    pub name: String,
    /// Absolute path of the game's install folder.
    pub install_dir: PathBuf,
}

// ------------------------------------------------------------------ VDF parsing

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Map(Vec<(String, Vdf)>),
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Vdf::Str(s)) => Some(s),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Map(e) => e,
            Vdf::Str(_) => &[],
        }
    }
}

fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(n) = chars.next() {
                                s.push(match n {
                                    'n' => '\n',
                                    't' => '\t',
                                    other => other,
                                });
                            }
                        }
                        '"' => break,
                        other => s.push(other),
                    }
                }
                out.push(format!("\"{s}"));
            }
            '{' | '}' => out.push(c.to_string()),
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Parse Valve's KeyValues text format (`"key" "value"` / `"key" { … }`).
pub fn parse_vdf(text: &str) -> Vdf {
    fn parse_map(tokens: &[String], pos: &mut usize) -> Vdf {
        let mut entries = Vec::new();
        while *pos < tokens.len() {
            let tok = &tokens[*pos];
            if tok == "}" {
                *pos += 1;
                break;
            }
            let Some(key) = tok.strip_prefix('"') else {
                *pos += 1;
                continue;
            };
            *pos += 1;
            let Some(next) = tokens.get(*pos) else { break };
            if next == "{" {
                *pos += 1;
                entries.push((key.to_string(), parse_map(tokens, pos)));
            } else if let Some(value) = next.strip_prefix('"') {
                *pos += 1;
                entries.push((key.to_string(), Vdf::Str(value.to_string())));
            }
        }
        Vdf::Map(entries)
    }
    let tokens = tokenize(text);
    let mut pos = 0;
    parse_map(&tokens, &mut pos)
}

// ------------------------------------------------------------------ discovery

/// Typical Steam installation folders on this platform.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(p) = std::env::var_os(var) {
                roots.push(PathBuf::from(p).join("Steam"));
            }
        }
        for drive in ["C", "D", "E", "F"] {
            roots.push(PathBuf::from(format!("{drive}:\\Steam")));
            roots.push(PathBuf::from(format!("{drive}:\\SteamLibrary")));
        }
    } else {
        let home = crate::expand_user("~");
        roots.push(home.join(".steam").join("steam"));
        roots.push(home.join(".local").join("share").join("Steam"));
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        roots.push(home.join("snap/steam/common/.local/share/Steam"));
    }
    roots
}

/// All Steam library folders (each containing `steamapps/`).
pub fn library_folders(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if p.join("steamapps").is_dir() {
            let canon = crate::clean_path(&p.canonicalize().unwrap_or(p));
            if !libs.contains(&canon) {
                libs.push(canon);
            }
        }
    };
    for root in roots {
        push(root.clone());
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        let Ok(text) = std::fs::read_to_string(&vdf_path) else {
            continue;
        };
        let vdf = parse_vdf(&text);
        let folders = vdf.get("libraryfolders").unwrap_or(&vdf);
        for (_, entry) in folders.entries() {
            // new format: "0" { "path" "…" }, old format: "1" "D:\\SteamLibrary"
            match entry {
                Vdf::Map(_) => {
                    if let Some(p) = entry.str("path") {
                        push(PathBuf::from(p));
                    }
                }
                Vdf::Str(p) if p.contains('/') || p.contains('\\') => push(PathBuf::from(p)),
                _ => {}
            }
        }
    }
    libs
}

/// Installed Steam games in the given library folders.
pub fn installed_apps(libraries: &[PathBuf]) -> Vec<SteamApp> {
    let mut apps = Vec::new();
    for lib in libraries {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let vdf = parse_vdf(&text);
            let Some(state) = vdf.get("AppState") else {
                continue;
            };
            let (Some(app_id), Some(app_name), Some(dir)) = (
                state.str("appid"),
                state.str("name"),
                state.str("installdir"),
            ) else {
                continue;
            };
            let install_dir = steamapps.join("common").join(dir);
            if install_dir.is_dir() {
                apps.push(SteamApp {
                    app_id: app_id.into(),
                    name: app_name.into(),
                    install_dir,
                });
            }
        }
    }
    apps
}

/// Convenience: everything installed in the default Steam locations.
pub fn detect() -> Vec<SteamApp> {
    installed_apps(&library_folders(&steam_roots()))
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Find the Steam app for a catalog game by name (punctuation/case-insensitive).
pub fn find_app<'a>(apps: &'a [SteamApp], names: &[&str]) -> Option<&'a SteamApp> {
    let wanted: Vec<String> = names
        .iter()
        .map(|n| normalize(n))
        .filter(|n| !n.is_empty())
        .collect();
    // Exact names only: "Arknights" must not match "Arknights: Endfield".
    apps.iter().find(|a| {
        let name = normalize(&a.name);
        wanted.iter().any(|w| name == *w)
    })
}

/// `steam://install/<id>`: Steam shows its install dialog for that app.
pub fn install_url(app_id: &str) -> String {
    format!("steam://install/{app_id}")
}

fn norm_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// App id from a Steam store search answer (`items[].{id,name}`): the item whose
/// name equals one of `names` (ignoring case/punctuation), else one that starts with it.
pub fn parse_store_search(doc: &serde_json::Value, names: &[String]) -> Option<(String, String)> {
    let items = doc.get("items")?.as_array()?;
    let want: Vec<String> = names
        .iter()
        .map(|n| norm_name(n))
        .filter(|n| !n.is_empty())
        .collect();
    let name_of = |i: &serde_json::Value| norm_name(i["name"].as_str().unwrap_or(""));
    // exact names only: "Arknights" must not pick "Arknights: Endfield"
    let pick = items
        .iter()
        .find(|i| want.iter().any(|w| name_of(i) == *w))?;
    Some((
        pick["id"].as_u64()?.to_string(),
        pick["name"].as_str()?.to_string(),
    ))
}

/// Look the game up in Steam's public store search. Returns `(app id, store name)`.
pub async fn store_app_id(names: &[String]) -> Result<Option<(String, String)>, String> {
    let client = reqwest::Client::builder()
        .user_agent(crate::USER_AGENT)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    for name in names {
        let doc: serde_json::Value = client
            .get("https://store.steampowered.com/api/storesearch/")
            .query(&[("term", name.as_str()), ("l", "english"), ("cc", "us")])
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Steam store: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Steam store: {e}"))?;
        if let Some(found) = parse_store_search(&doc, names) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// `steam://rungameid/<id>` URL for launching through the Steam client.
pub fn launch_url(app_id: &str) -> String {
    format!("steam://rungameid/{app_id}")
}

/// Map of normalized Steam name → app (handy for UI listings).
pub fn by_name(apps: &[SteamApp]) -> HashMap<String, SteamApp> {
    apps.iter()
        .map(|a| (normalize(&a.name), a.clone()))
        .collect()
}

pub fn is_installed(path: &Path) -> bool {
    path.is_dir()
}

#[cfg(test)]
mod store_tests {
    #[test]
    fn picks_the_matching_store_item() {
        let doc: serde_json::Value = serde_json::from_str(
            r#"{"items":[{"id":1,"name":"Blue Archive Soundtrack"},{"id":3557620,"name":"Blue Archive"},{"id":2,"name":"Other"}]}"#,
        )
        .unwrap();
        let names = vec!["Blue Archive".to_string()];
        assert_eq!(
            super::parse_store_search(&doc, &names),
            Some(("3557620".into(), "Blue Archive".into()))
        );
        assert_eq!(super::parse_store_search(&doc, &["Nope".to_string()]), None);
        // a spin-off with the same prefix is not the game
        let doc: serde_json::Value =
            serde_json::from_str(r#"{"items":[{"id":4732690,"name":"Arknights: Endfield"}]}"#)
                .unwrap();
        assert_eq!(
            super::parse_store_search(&doc, &["Arknights".to_string()]),
            None
        );
        assert_eq!(super::install_url("42"), "steam://install/42");
    }
}

/// Real-server check: the store search finds the Steam games.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn live_steam_store_ids() {
        let games = crate::games::GameRegistry::builtin().games;
        for g in games.iter().filter(|g| !g.steam_names.is_empty()) {
            match super::store_app_id(&g.steam_names).await {
                Ok(Some((id, name))) => println!("LIVE steam {}: {id} ({name})", g.id),
                Ok(None) => println!("LIVE steam {}: not found in the store", g.id),
                Err(e) => println!("LIVE steam {}: ERROR {e}", g.id),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_library_folders_and_manifests() {
        let root = std::env::temp_dir().join(format!("gachahub-steam-{}", uuid::Uuid::new_v4()));
        let second = root.join("SecondLibrary");
        std::fs::create_dir_all(root.join("steamapps/common/GF2Exilium")).unwrap();
        std::fs::create_dir_all(second.join("steamapps/common/Wuthering Waves")).unwrap();
        std::fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"apps\" {{ \"1\" \"2\" }}\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                root.display().to_string().replace('\\', "\\\\"),
                second.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        std::fs::write(
            root.join("steamapps/appmanifest_111.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"111\"\n\t\"name\"\t\t\"GIRLS' FRONTLINE 2: EXILIUM\"\n\t\"installdir\"\t\t\"GF2Exilium\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            second.join("steamapps/appmanifest_222.acf"),
            "// comment\n\"AppState\" { \"appid\" \"222\" \"name\" \"Wuthering Waves\" \"installdir\" \"Wuthering Waves\" }",
        )
        .unwrap();
        // manifest whose folder is missing (uninstalled) is ignored
        std::fs::write(
            root.join("steamapps/appmanifest_333.acf"),
            "\"AppState\" { \"appid\" \"333\" \"name\" \"Gone\" \"installdir\" \"Gone\" }",
        )
        .unwrap();

        let libs = library_folders(&[root.clone()]);
        assert_eq!(libs.len(), 2);
        let apps = installed_apps(&libs);
        assert_eq!(apps.len(), 2);
        let gfl = find_app(&apps, &["Girls' Frontline 2: Exilium"]).unwrap();
        assert_eq!(gfl.app_id, "111");
        assert!(gfl.install_dir.ends_with("GF2Exilium"));
        assert_eq!(find_app(&apps, &["WUTHERING WAVES"]).unwrap().app_id, "222");
        assert!(find_app(&apps, &["Blue Archive"]).is_none());
        // exact names only: a longer title is not matched by its prefix
        assert!(find_app(&apps, &["Girls"]).is_none());
        assert_eq!(launch_url("111"), "steam://rungameid/111");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn vdf_handles_escapes_and_nesting() {
        let v = parse_vdf(r#""a" { "b" "C:\\Games\\X" "c" { "d" "e" } }"#);
        assert_eq!(v.get("a").unwrap().str("b"), Some("C:\\Games\\X"));
        assert_eq!(v.get("a").unwrap().get("c").unwrap().str("d"), Some("e"));
    }
}

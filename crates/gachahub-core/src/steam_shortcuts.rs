//! Add GachaHub (and single games) to Steam as "non-Steam games", so they
//! show up in the Steam Deck's Game Mode / Big Picture.
//!
//! Steam keeps them in `userdata/<account>/config/shortcuts.vdf`, a binary
//! KeyValues file. Existing entries are preserved; an entry with the same
//! name and command is not added twice. Steam reads the file at start-up,
//! so it has to be restarted afterwards.

use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ binary VDF

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Map(Vec<(String, Value)>),
    Str(String),
    Int(i32),
    Float(f32),
    U64(u64),
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(m) => m
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
}

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let start = *pos;
    let end = data[start..]
        .iter()
        .position(|b| *b == 0)
        .ok_or("unterminated string")?;
    *pos = start + end + 1;
    Ok(String::from_utf8_lossy(&data[start..start + end]).into_owned())
}

fn read_map(data: &[u8], pos: &mut usize) -> Result<Vec<(String, Value)>, String> {
    let mut out = Vec::new();
    loop {
        let ty = *data.get(*pos).ok_or("unexpected end of file")?;
        *pos += 1;
        if ty == 0x08 {
            return Ok(out);
        }
        let key = read_cstr(data, pos)?;
        let take = |pos: &mut usize, n: usize| -> Result<&[u8], String> {
            let s = data.get(*pos..*pos + n).ok_or("unexpected end of file")?;
            *pos += n;
            Ok(s)
        };
        let value = match ty {
            0x00 => Value::Map(read_map(data, pos)?),
            0x01 => Value::Str(read_cstr(data, pos)?),
            0x02 => Value::Int(i32::from_le_bytes(take(pos, 4)?.try_into().unwrap())),
            0x03 => Value::Float(f32::from_le_bytes(take(pos, 4)?.try_into().unwrap())),
            0x07 => Value::U64(u64::from_le_bytes(take(pos, 8)?.try_into().unwrap())),
            other => return Err(format!("unknown value type {other:#x}")),
        };
        out.push((key, value));
    }
}

/// Parse a binary VDF file (a top-level map ended by 0x08).
pub fn parse(data: &[u8]) -> Result<Value, String> {
    if data.is_empty() {
        return Ok(Value::Map(Vec::new()));
    }
    let mut pos = 0;
    Ok(Value::Map(read_map(data, &mut pos)?))
}

fn write_map(out: &mut Vec<u8>, map: &[(String, Value)]) {
    for (k, v) in map {
        let ty = match v {
            Value::Map(_) => 0x00,
            Value::Str(_) => 0x01,
            Value::Int(_) => 0x02,
            Value::Float(_) => 0x03,
            Value::U64(_) => 0x07,
        };
        out.push(ty);
        out.extend_from_slice(k.as_bytes());
        out.push(0);
        match v {
            Value::Map(m) => write_map(out, m),
            Value::Str(s) => {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
            Value::Int(i) => out.extend_from_slice(&i.to_le_bytes()),
            Value::Float(f) => out.extend_from_slice(&f.to_le_bytes()),
            Value::U64(u) => out.extend_from_slice(&u.to_le_bytes()),
        }
    }
    out.push(0x08);
}

pub fn serialize(root: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    if let Value::Map(m) = root {
        write_map(&mut out, m);
    }
    out
}

// ------------------------------------------------------------------ shortcuts

/// One non-Steam game entry.
#[derive(Debug, Clone)]
pub struct Shortcut {
    pub name: String,
    /// Program to start.
    pub exe: PathBuf,
    pub start_dir: PathBuf,
    pub launch_options: String,
    pub icon: Option<PathBuf>,
}

fn quote(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

/// Steam's id for a non-Steam shortcut (used for artwork and launching).
pub fn shortcut_app_id(exe_quoted: &str, name: &str) -> u32 {
    let mut h = crc32fast_like(format!("{exe_quoted}{name}").as_bytes());
    h |= 0x8000_0000;
    h
}

/// CRC-32 (IEEE), as used by Steam for shortcut ids.
fn crc32fast_like(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Add `shortcut` to a parsed shortcuts.vdf. Returns false if it already exists.
pub fn add_to(root: &mut Value, shortcut: &Shortcut) -> bool {
    let Value::Map(top) = root else { return false };
    if !top.iter().any(|(k, _)| k.eq_ignore_ascii_case("shortcuts")) {
        top.push(("shortcuts".into(), Value::Map(Vec::new())));
    }
    let list = top
        .iter_mut()
        .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
        .map(|(_, v)| v)
        .unwrap();
    let Value::Map(entries) = list else {
        return false;
    };
    let exe = quote(&shortcut.exe);
    let exists = entries.iter().any(|(_, e)| {
        let name = e
            .get("AppName")
            .or_else(|| e.get("appname"))
            .and_then(Value::as_str);
        let opts = e.get("LaunchOptions").and_then(Value::as_str).unwrap_or("");
        let cmd = e
            .get("Exe")
            .or_else(|| e.get("exe"))
            .and_then(Value::as_str);
        name == Some(shortcut.name.as_str())
            && cmd == Some(exe.as_str())
            && opts == shortcut.launch_options
    });
    if exists {
        return false;
    }
    let next = entries
        .iter()
        .filter_map(|(k, _)| k.parse::<u32>().ok())
        .max()
        .map(|n| n + 1)
        .unwrap_or(0);
    let id = shortcut_app_id(&exe, &shortcut.name);
    let entry = Value::Map(vec![
        ("appid".into(), Value::Int(id as i32)),
        ("AppName".into(), Value::Str(shortcut.name.clone())),
        ("Exe".into(), Value::Str(exe)),
        ("StartDir".into(), Value::Str(quote(&shortcut.start_dir))),
        (
            "icon".into(),
            Value::Str(
                shortcut
                    .icon
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            ),
        ),
        ("ShortcutPath".into(), Value::Str(String::new())),
        (
            "LaunchOptions".into(),
            Value::Str(shortcut.launch_options.clone()),
        ),
        ("IsHidden".into(), Value::Int(0)),
        ("AllowDesktopConfig".into(), Value::Int(1)),
        ("AllowOverlay".into(), Value::Int(1)),
        ("OpenVR".into(), Value::Int(0)),
        ("Devkit".into(), Value::Int(0)),
        ("DevkitGameID".into(), Value::Str(String::new())),
        ("DevkitOverrideAppID".into(), Value::Int(0)),
        ("LastPlayTime".into(), Value::Int(0)),
        ("FlatpakAppID".into(), Value::Str(String::new())),
        (
            "tags".into(),
            Value::Map(vec![("0".into(), Value::Str("GachaHub".into()))]),
        ),
    ]);
    entries.push((next.to_string(), entry));
    true
}

/// All Steam accounts' shortcuts.vdf files (existing or to be created).
pub fn shortcut_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in crate::steam::steam_roots() {
        let Ok(users) = std::fs::read_dir(root.join("userdata")) else {
            continue;
        };
        for u in users.flatten() {
            let name = u.file_name().to_string_lossy().into_owned();
            // "0" and "anonymous" are not real accounts
            if name.chars().all(|c| c.is_ascii_digit()) && name != "0" {
                let f = u.path().join("config").join("shortcuts.vdf");
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    out
}

/// Add the shortcuts to every Steam account on this machine.
/// Returns (accounts touched, shortcuts added).
pub fn add(shortcuts: &[Shortcut]) -> Result<(usize, usize), String> {
    let files = shortcut_files();
    if files.is_empty() {
        return Err("no Steam account found – start Steam once and log in".into());
    }
    let mut added = 0;
    for file in &files {
        let data = std::fs::read(file).unwrap_or_default();
        let mut root = parse(&data).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut changed = false;
        for s in shortcuts {
            if add_to(&mut root, s) {
                added += 1;
                changed = true;
            }
        }
        if changed {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            if file.exists() {
                let _ = std::fs::copy(file, file.with_extension("vdf.gachahub-backup"));
            }
            let tmp = file.with_extension("vdf.tmp");
            std::fs::write(&tmp, serialize(&root)).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, file).map_err(|e| e.to_string())?;
        }
    }
    Ok((files.len(), added))
}

/// Shortcut that opens GachaHub itself.
pub fn gachahub_shortcut(icon: Option<PathBuf>) -> Result<Shortcut, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = crate::clean_path(&exe);
    Ok(Shortcut {
        name: "GachaHub".into(),
        start_dir: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
        exe,
        launch_options: String::new(),
        icon,
    })
}

/// Shortcut that starts one game directly through GachaHub (`--launch <id>`).
pub fn game_shortcut(game_id: &str, name: &str, icon: Option<PathBuf>) -> Result<Shortcut, String> {
    let mut s = gachahub_shortcut(icon)?;
    s.name = name.to_string();
    s.launch_options = format!("--launch {game_id}");
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_add_without_duplicates() {
        // an existing file with one shortcut (as written by Steam)
        let mut existing = Value::Map(vec![(
            "shortcuts".into(),
            Value::Map(vec![(
                "0".into(),
                Value::Map(vec![
                    ("appid".into(), Value::Int(-123)),
                    ("AppName".into(), Value::Str("Other".into())),
                    ("Exe".into(), Value::Str("\"/usr/bin/other\"".into())),
                    ("LastPlayTime".into(), Value::Int(5)),
                    ("tags".into(), Value::Map(vec![])),
                ]),
            )]),
        )]);
        let bytes = serialize(&existing);
        assert_eq!(parse(&bytes).unwrap(), existing);

        let s = Shortcut {
            name: "Genshin Impact".into(),
            exe: PathBuf::from("/home/deck/.local/bin/gachahub"),
            start_dir: PathBuf::from("/home/deck/.local/bin"),
            launch_options: "--launch genshin".into(),
            icon: None,
        };
        assert!(add_to(&mut existing, &s));
        assert!(!add_to(&mut existing, &s), "no duplicate");
        let back = parse(&serialize(&existing)).unwrap();
        let list = back.get("shortcuts").unwrap();
        let Value::Map(entries) = list else { panic!() };
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].0, "1");
        let e = &entries[1].1;
        assert_eq!(
            e.get("Exe").and_then(Value::as_str),
            Some("\"/home/deck/.local/bin/gachahub\"")
        );
        assert_eq!(
            e.get("LaunchOptions").and_then(Value::as_str),
            Some("--launch genshin")
        );
        assert!(
            matches!(e.get("appid"), Some(Value::Int(i)) if *i < 0),
            "high bit set"
        );
    }

    #[test]
    fn crc32_matches_reference() {
        assert_eq!(crc32fast_like(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn empty_or_missing_file_starts_fresh() {
        let mut root = parse(&[]).unwrap();
        let s = Shortcut {
            name: "GachaHub".into(),
            exe: PathBuf::from("/x/gachahub"),
            start_dir: PathBuf::from("/x"),
            launch_options: String::new(),
            icon: None,
        };
        assert!(add_to(&mut root, &s));
        let bytes = serialize(&root);
        assert_eq!(bytes[0], 0x00);
        assert!(bytes.ends_with(&[0x08, 0x08, 0x08]));
    }
}

/// End-to-end with a fake Steam installation. Changes $HOME → run alone:
/// `cargo test -p gachahub-core steam_shortcuts_e2e -- --ignored`
#[cfg(all(test, unix))]
mod e2e {
    use super::*;

    #[test]
    #[ignore]
    fn steam_shortcuts_e2e() {
        let home = std::env::temp_dir().join(format!("gachahub-steam-{}", std::process::id()));
        let cfg = home.join(".local/share/Steam/userdata/123456/config");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::create_dir_all(home.join(".local/share/Steam/steamapps")).unwrap();
        // existing shortcut written "by Steam"
        let mut existing = parse(&[]).unwrap();
        add_to(
            &mut existing,
            &Shortcut {
                name: "Heroic".into(),
                exe: "/usr/bin/heroic".into(),
                start_dir: "/usr/bin".into(),
                launch_options: String::new(),
                icon: None,
            },
        );
        std::fs::write(cfg.join("shortcuts.vdf"), serialize(&existing)).unwrap();
        std::env::set_var("HOME", &home);
        let s = vec![
            gachahub_shortcut(None).unwrap(),
            game_shortcut("genshin", "Genshin Impact", None).unwrap(),
        ];
        assert_eq!(add(&s).unwrap(), (1, 2));
        assert_eq!(add(&s).unwrap(), (1, 0), "second run adds nothing");
        let back = parse(&std::fs::read(cfg.join("shortcuts.vdf")).unwrap()).unwrap();
        let Value::Map(list) = back.get("shortcuts").unwrap() else {
            panic!()
        };
        let names: Vec<_> = list
            .iter()
            .filter_map(|(_, e)| e.get("AppName").and_then(Value::as_str))
            .collect();
        assert_eq!(names, ["Heroic", "GachaHub", "Genshin Impact"]);
        assert!(cfg.join("shortcuts.vdf.gachahub-backup").exists());
        println!("E2E ok: {names:?}");
        let _ = std::fs::remove_dir_all(&home);
    }
}

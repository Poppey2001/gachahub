//! GachaHub core library.
//!
//! Everything that is not UI lives here: the game registry, provider metadata,
//! the resumable download manager, Wine/Proton runner management, the mod
//! manager, XXMI integration, post-install detection and persistent settings.

pub mod bluepoch;
pub mod compat;
pub mod download_manager;
pub mod events;
pub mod exe_icon;
pub mod games;
pub mod hypergryph;
pub mod install;
pub mod kuro;
pub mod launcher;
pub mod mod_manager;
pub mod mods;
pub mod mover;
pub mod official;
pub mod official_icons;
pub mod platform;
pub mod postinstall;
pub mod providers;
pub mod pwpatcher;
pub mod runners;
pub mod seasun;
pub mod self_update;
pub mod session;
pub mod settings;
pub mod sevenzip;
pub mod sophon;
pub mod steam;
pub mod steam_shortcuts;
pub mod sunborn;
pub mod umu;
pub mod webview2;
pub mod xxmi;

pub use events::{CoreEvent, EventSink};
pub use games::{Game, GameRegistry};

/// App version. Release builds get the exact release version (e.g. `0.16.1-pre.42`)
/// injected through the `GACHAHUB_VERSION` environment variable at build time.
pub const VERSION: &str = match option_env!("GACHAHUB_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
pub const USER_AGENT: &str = concat!("GachaHub/", env!("CARGO_PKG_VERSION"));

/// Expand a leading `~` to the user's home directory.
/// Remove Windows' verbatim prefix (`\\?\C:\…` → `C:\…`, `\\?\UNC\srv\…` → `\\srv\…`)
/// that `canonicalize` adds; such paths confuse games, Wine and users.
pub fn clean_path_str(p: &str) -> String {
    if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = p.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        p.to_string()
    }
}

pub fn clean_path(p: &std::path::Path) -> std::path::PathBuf {
    std::path::PathBuf::from(clean_path_str(&p.to_string_lossy()))
}

pub fn expand_user(raw: &str) -> std::path::PathBuf {
    let raw = raw.trim();
    if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            let home = std::path::PathBuf::from(home);
            return if raw.len() == 1 {
                home
            } else {
                home.join(&raw[2..])
            };
        }
    }
    std::path::PathBuf::from(raw)
}

#[cfg(test)]
mod path_tests {
    #[test]
    fn strips_verbatim_prefix() {
        assert_eq!(
            super::clean_path_str(r"\\?\F:\SteamLibrary\steamapps"),
            r"F:\SteamLibrary\steamapps"
        );
        assert_eq!(super::clean_path_str(r"\\?\UNC\nas\games"), r"\\nas\games");
        assert_eq!(super::clean_path_str("/home/a"), "/home/a");
    }
}

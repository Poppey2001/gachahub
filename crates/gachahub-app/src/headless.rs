//! `gachahub --launch <game-id>`: start one game without the launcher window.
//!
//! Used by Steam shortcuts (Steam Deck Game Mode / Big Picture): the process
//! lives as long as the game, so Steam shows it as running, and the play time
//! is added to GachaHub's statistics afterwards.

use gachahub_core::{settings::Config, GameRegistry};

/// Start the game and wait for it. Err = could not start (the UI is opened instead).
pub fn launch(game_id: &str) -> Result<(), String> {
    let cfg = Config::load();
    crate::i18n::set_language(cfg.global.language);
    let game = GameRegistry::builtin()
        .games
        .into_iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| format!("unknown game '{game_id}'"))?;
    let gs = cfg.games.get(game_id);
    // Steam games run through Steam itself
    if let Some(app_id) = gs.and_then(|g| g.steam_app_id.clone()) {
        return open::that_detached(gachahub_core::steam::launch_url(&app_id))
            .map_err(|e| format!("Steam: {e}"));
    }
    let r = cfg.resolved(game_id);
    let (_, child) = crate::app::GachaHubApp::spawn_game_process(&game, &r, &cfg.global)?;
    let session = gachahub_core::session::GameSession::new(child, &r.executable_path);
    let secs = session.wait();

    // reload: the UI may have changed settings while the game ran
    let mut cfg = Config::load();
    let gs = cfg.game_mut(game_id);
    gs.playtime_seconds += secs;
    gs.last_played_unix = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    );
    cfg.save()
}

/// `gachahub --add-to-steam`: add GachaHub and every installed non-Steam game to
/// Steam (used by the Linux installer on the Steam Deck). Prints the result.
pub fn add_to_steam() -> Result<String, String> {
    let cfg = Config::load();
    let registry = GameRegistry::builtin();
    let icon = crate::pages::gachahub_icon_file();
    let mut shortcuts = vec![gachahub_core::steam_shortcuts::gachahub_shortcut(icon)?];
    for id in &cfg.library {
        let Some(gs) = cfg.games.get(id) else {
            continue;
        };
        let installed = gs.executable_path.as_deref().is_some_and(|p| !p.is_empty());
        if !installed || gs.steam_app_id.is_some() {
            continue;
        }
        if let Some(game) = registry.games.iter().find(|g| &g.id == id) {
            let icon = crate::app::official_icon_cache(id);
            shortcuts.push(gachahub_core::steam_shortcuts::game_shortcut(
                id,
                &game.name,
                icon.is_file().then_some(icon),
            )?);
        }
    }
    let (accounts, added) = gachahub_core::steam_shortcuts::add(&shortcuts)?;
    Ok(format!(
        "{added} Eintrag/Einträge in {accounts} Steam-Konto/Konten hinzugefügt"
    ))
}

/// `--launch <id>` / `--launch=<id>` from the command line.
pub fn launch_arg(args: &[String]) -> Option<String> {
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--launch" {
            return it.next().cloned();
        }
        if let Some(id) = a.strip_prefix("--launch=") {
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_launch_argument() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            super::launch_arg(&a(&["gachahub", "--launch", "genshin"])).as_deref(),
            Some("genshin")
        );
        assert_eq!(
            super::launch_arg(&a(&["gachahub", "--launch=hsr"])).as_deref(),
            Some("hsr")
        );
        assert_eq!(super::launch_arg(&a(&["gachahub"])), None);
    }
}

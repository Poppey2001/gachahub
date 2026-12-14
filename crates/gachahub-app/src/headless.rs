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

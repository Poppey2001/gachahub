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

/// `gachahub --selftest <id> [folder]`: install one game with GachaHub's own downloader,
/// start it through umu/Proton for 90 s and write a report (`gachahub-selftest-<id>.txt`
/// in the current folder). For testing games on a real machine (Steam Deck, PC).
#[cfg(target_os = "linux")]
pub fn selftest(game_id: &str, folder: Option<&str>) -> Result<String, String> {
    use gachahub_core::{download_manager, install, launcher, umu, CoreEvent, EventSink};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    let mut report = String::new();
    let mut say = |line: String| {
        println!("{line}");
        report.push_str(&line);
        report.push('\n');
    };
    let dir = std::path::PathBuf::from(folder.map(String::from).unwrap_or_else(|| {
        format!(
            "{}/GachaHub-selftest/{game_id}",
            std::env::var("HOME").unwrap_or_else(|_| ".".into())
        )
    }));
    // set before the runtime starts its worker threads (set_var is not thread-safe)
    let _ = std::fs::create_dir_all(&dir);
    unsafe { std::env::set_var("GACHAHUB_LAUNCH_LOG", dir.join("umu-output.txt")) };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let outcome: Result<(), String> = rt.block_on(async {
        let umu_run = match umu::find() {
            Some(p) => p,
            None => umu::install().await?,
        };
        say(format!("umu: {}", umu_run.display()));
        let last: Arc<Mutex<Option<install::InstallJob>>> = Arc::new(Mutex::new(None));
        let sink: EventSink = {
            let last = last.clone();
            Arc::new(move |ev| {
                if let CoreEvent::Download(j) = ev {
                    *last.lock().unwrap() = Some(j);
                }
            })
        };
        // Games that only start through the publisher's launcher (Silver Palace):
        // unpack the launcher, install WebView2, start it – there is no game download.
        let reg = gachahub_core::games::GameRegistry::builtin();
        if let Some(g) = reg
            .games
            .iter()
            .find(|g| g.id == game_id && !g.launch_via.is_empty() && !g.official_launchers.is_empty())
        {
            let prefix = dir.join("prefix");
            let installer = gachahub_core::official::download_installer(
                &g.official_launchers[0],
                &dir.join("installer"),
                |_, _| {},
            )
            .await?;
            say(format!("Installer: {}", installer.display()));
            let launcher_exe = tokio::task::block_in_place(|| {
                gachahub_core::official::unpack_launcher(&installer, &g.launch_via, &prefix)
            })?;
            say(format!("Launcher entpackt: {}", launcher_exe.display()));
            if gachahub_core::webview2::needed(game_id, None) {
                let wv = tokio::task::block_in_place(gachahub_core::webview2::installer_blocking)?;
                let env = std::collections::HashMap::new();
                let (_, mut c) = launcher::launch_exe(
                    game_id,
                    &wv.to_string_lossy(),
                    "auto",
                    "",
                    "",
                    &prefix.to_string_lossy(),
                    gachahub_core::webview2::install_args(),
                    env,
                    false,
                    false,
                    false,
                    false,
                )?;
                let t = std::time::Instant::now();
                while c.try_wait().ok().flatten().is_none() && t.elapsed() < Duration::from_secs(900) {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                if c.try_wait().ok().flatten().is_none() {
                    let _ = c.kill();
                    let _ = c.wait();
                    say("WebView2-Installer nach 900 s abgebrochen".into());
                }
                let ok = gachahub_core::webview2::installed(&prefix);
                say(format!("WebView2 installiert: {ok}"));
                if !ok {
                    return Err("WebView2 konnte nicht installiert werden".into());
                }
            }
            let log_dir = dir.join("proton-logs");
            let _ = std::fs::create_dir_all(&log_dir);
            let mut env = std::collections::HashMap::new();
            env.insert("PROTON_LOG".to_string(), "1".to_string());
            env.insert("PROTON_LOG_DIR".to_string(), log_dir.to_string_lossy().into_owned());
            let (res, mut child) = launcher::launch_exe(
                game_id,
                &launcher_exe.to_string_lossy(),
                "auto",
                "",
                "",
                &prefix.to_string_lossy(),
                g.launch_via_args.clone(),
                env,
                false,
                false,
                false,
                false,
            )?;
            say(format!("Start: {}", res.command_preview));
            for secs in [30u64, 60, 90] {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let up = std::process::Command::new("pgrep")
                    .args(["-f", "SilverPalace"])
                    .output()
                    .is_ok_and(|o| o.status.success());
                say(format!(
                    "nach {secs}s: Launcher läuft={up}, Wrapper beendet={:?}",
                    child.try_wait().ok().flatten().map(|s| s.code())
                ));
            }
            let _ = child.kill();
            let _ = std::process::Command::new("pkill").args(["-f", "SilverPalace"]).status();
            if let Ok(t) = std::fs::read_to_string(dir.join("umu-output.txt")) {
                say("--- umu-Ausgabe (letzte Zeilen) ---".into());
                for l in t.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev() {
                    say(l.chars().take(220).collect());
                }
            }
            say("Hinweis: nur der Launcher wird geprüft; das Spiel selbst lädt man darin.".into());
            return Ok(());
        }
        let opts = download_manager::DownloadOptions::default();
        let job = download_manager::start(
            sink,
            game_id.to_string(),
            dir.to_string_lossy().into_owned(),
            opts,
        )
        .await?;
        say(format!(
            "Download: {:.1} GB nach {}",
            job.total_bytes as f64 / 1e9,
            dir.display()
        ));
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let j = last.lock().unwrap().clone();
            if let Some(j) = j {
                println!("  {:.0}% {}", j.progress * 100.0, j.phase);
                match j.phase.as_str() {
                    "ready" => break,
                    "error" | "cancelled" => {
                        return Err(format!("Download fehlgeschlagen: {:?}", j.message))
                    }
                    _ => {}
                }
            }
        }
        let exe = install::find_executable(&dir, game_id).ok_or("keine Spiel-EXE gefunden")?;
        say(format!("EXE: {}", exe.display()));
        let log_dir = dir.join("proton-logs");
        let _ = std::fs::create_dir_all(&log_dir);
        let mut env = std::collections::HashMap::new();
        env.insert("PROTON_LOG".to_string(), "1".to_string());
        env.insert(
            "PROTON_LOG_DIR".to_string(),
            log_dir.to_string_lossy().into_owned(),
        );
        let prefix = dir.join("prefix");
        // keep umu/Proton's own messages for the report
        let (res, mut child) = launcher::launch_exe(
            game_id,
            &exe.to_string_lossy(),
            "auto",
            "",
            "",
            &prefix.to_string_lossy(),
            Vec::new(),
            env,
            false,
            false,
            false,
            false,
        )?;
        say(format!("Start: {}", res.command_preview));
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        for secs in [30u64, 60, 90] {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let up = std::process::Command::new("pgrep")
                .args(["-f", &name])
                .output()
                .is_ok_and(|o| o.status.success());
            say(format!(
                "nach {secs}s: Prozess läuft={up}, Wrapper beendet={:?}",
                child.try_wait().ok().flatten().map(|s| s.code())
            ));
        }
        let _ = child.kill();
        let _ = std::process::Command::new("pkill")
            .args(["-f", &name])
            .status();
        say(format!("Proton-Logs: {}", log_dir.display()));
        if let Ok(t) = std::fs::read_to_string(dir.join("umu-output.txt")) {
            let tail: Vec<&str> = t.lines().rev().take(40).collect();
            say("--- umu-Ausgabe (letzte Zeilen) ---".into());
            for l in tail.into_iter().rev() {
                say(l.chars().take(220).collect());
            }
        }
        say(format!(
            "Benutzer: {}",
            std::env::var("USER").unwrap_or_default()
        ));
        Ok(())
    });
    if let Err(e) = &outcome {
        report.push_str(&format!("FEHLER: {e}\n"));
    }
    let file = format!("gachahub-selftest-{game_id}.txt");
    let _ = std::fs::write(&file, &report);
    outcome.map(|_| format!("Bericht: {file}"))
}

#[cfg(not(target_os = "linux"))]
pub fn selftest(_game_id: &str, _folder: Option<&str>) -> Result<String, String> {
    Err("--selftest gibt es nur unter Linux".into())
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

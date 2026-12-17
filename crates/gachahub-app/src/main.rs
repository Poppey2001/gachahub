//! GachaHub – native launcher for gacha games, written entirely in Rust.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod gamepad;
mod headless;
mod i18n;
mod pages;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    gachahub_core::self_update::cleanup_old_versions();
    // Steam shortcut: start one game directly (Game Mode / Big Picture)
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--add-to-steam") {
        match headless::add_to_steam() {
            Ok(msg) => {
                println!("GachaHub: {msg}");
                return Ok(());
            }
            Err(e) => {
                eprintln!("GachaHub: {e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let id = args.get(i + 1).cloned().unwrap_or_default();
        match headless::selftest(&id, args.get(i + 2).map(String::as_str)) {
            Ok(msg) => {
                println!("GachaHub: {msg}");
                return Ok(());
            }
            Err(e) => {
                eprintln!("GachaHub: {e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(game_id) = headless::launch_arg(&args) {
        match headless::launch(&game_id) {
            Ok(()) => return Ok(()),
            // could not start → show the launcher with the error on the game page
            Err(e) => {
                eprintln!("GachaHub: {game_id}: {e}");
                // SAFETY: single-threaded at this point (before the UI starts)
                unsafe { std::env::set_var("GACHAHUB_STARTUP_ERROR", format!("{game_id}\n{e}")) };
            }
        }
    }
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/gachahub-icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GachaHub")
        .with_app_id("gachahub")
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([1024.0, 640.0]);
    // handhelds (Steam Deck 1280×800 …): fill the screen
    if gachahub_core::umu::gaming_distro().is_some() {
        viewport = viewport.with_maximized(true);
    }
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "GachaHub",
        options,
        Box::new(|cc| Ok(Box::new(app::GachaHubApp::new(cc)))),
    )
}

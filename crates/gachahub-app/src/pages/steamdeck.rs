//! Steam / Steam Deck integration: add GachaHub and games to Steam (Game Mode),
//! umu-launcher status.

use crate::{
    app::{GachaHubApp, ToastKind},
    backend::Msg,
    i18n::tr,
    theme,
};
use eframe::egui::{self, RichText};
use std::path::PathBuf;

/// GachaHub's icon as a PNG file Steam can show.
pub fn gachahub_icon_file() -> Option<PathBuf> {
    let dir = directories::ProjectDirs::from("", "", "gachahub")?
        .data_dir()
        .to_path_buf();
    let path = dir.join("gachahub-icon.png");
    if !path.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, include_bytes!("../../assets/gachahub-icon.png")).ok()?;
    }
    Some(path)
}

impl GachaHubApp {
    /// Add GachaHub itself and/or games (`--launch <id>`) to Steam.
    pub fn add_to_steam(&mut self, include_launcher: bool, games: Vec<String>) {
        let mut shortcuts = Vec::new();
        if include_launcher {
            match gachahub_core::steam_shortcuts::gachahub_shortcut(gachahub_icon_file()) {
                Ok(s) => shortcuts.push(s),
                Err(e) => return self.toast(ToastKind::Error, e),
            }
        }
        for id in games {
            let Some(game) = self.game(&id).cloned() else {
                continue;
            };
            let icon = crate::app::official_icon_cache(&id);
            let icon = icon.is_file().then_some(icon);
            match gachahub_core::steam_shortcuts::game_shortcut(&id, &game.name, icon) {
                Ok(s) => shortcuts.push(s),
                Err(e) => return self.toast(ToastKind::Error, e),
            }
        }
        self.backend.blocking(move || {
            Msg::Notice(gachahub_core::steam_shortcuts::add(&shortcuts).map(|(accounts, added)| {
                if added == 0 {
                    tr("Ist schon in Steam eingetragen.", "Already added to Steam.").to_string()
                } else {
                    format!(
                        "{added} {} ({accounts} {}). {}",
                        tr("Eintrag/Einträge zu Steam hinzugefügt", "entry/entries added to Steam"),
                        tr("Steam-Konto/Konten", "Steam account(s)"),
                        tr(
                            "Steam neu starten, dann erscheint es in der Bibliothek und im Gaming-Modus.",
                            "Restart Steam – then it appears in your library and in Game Mode.",
                        )
                    )
                }
            }))
        });
    }

    /// Installed games that can be added to Steam (Steam games are there already).
    pub fn steam_addable_games(&self) -> Vec<String> {
        self.cfg
            .library
            .iter()
            .filter(|id| {
                !self.is_steam_game(id) && !self.cfg.resolved(id).executable_path.is_empty()
            })
            .cloned()
            .collect()
    }

    pub fn install_umu(&mut self) {
        self.busy.insert("umu".into());
        self.backend.spawn(async move {
            Msg::UmuInstalled(
                gachahub_core::umu::install()
                    .await
                    .map(|p| p.to_string_lossy().into_owned()),
            )
        });
    }

    /// Settings → General: "Steam & Steam Deck" card.
    pub fn settings_steam_card(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        theme::section_label(ui, tr("Steam & Steam Deck", "Steam & Steam Deck"));
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(distro) = gachahub_core::umu::gaming_distro() {
                ui.label(
                    RichText::new(format!("🎮 {distro} {}", tr("erkannt", "detected")))
                        .font(theme::font_semi(13.0))
                        .color(theme::OK),
                );
                ui.add_space(4.0);
            }
            ui.label(
                RichText::new(tr(
                    "Im Gaming-Modus siehst du nur, was in Steam eingetragen ist. GachaHub kann sich selbst und deine installierten Spiele als „Nicht-Steam-Spiele“ eintragen – Spiele starten dann direkt, ohne Launcher-Fenster.",
                    "Game Mode only shows what is in Steam. GachaHub can add itself and your installed games as \"non-Steam games\" – games then start directly, without the launcher window.",
                ))
                .font(theme::font(11.5))
                .color(theme::MUTED),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("🎮  GachaHub zu Steam hinzufügen", "🎮  Add GachaHub to Steam")).clicked() {
                    self.add_to_steam(true, Vec::new());
                }
                let games = self.steam_addable_games();
                let label = format!(
                    "{} ({})",
                    tr("🎮  Installierte Spiele hinzufügen", "🎮  Add installed games"),
                    games.len()
                );
                if ui.add_enabled(!games.is_empty(), egui::Button::new(label)).clicked() {
                    self.add_to_steam(false, games);
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(
                    "Danach Steam neu starten. Steuerung im Launcher: Steam-Eingabe-Vorlage „Gamepad mit Maus-Trackpad“ (Touchscreen und Trackpad funktionieren direkt).",
                    "Restart Steam afterwards. Controls in the launcher: Steam Input template \"Gamepad with Mouse Trackpad\" (touchscreen and trackpad work directly).",
                ))
                .font(theme::font(11.0))
                .color(theme::MUTED),
            );

            ui.add_space(6.0);
            changed |= ui.checkbox(
                &mut self.cfg.global.steam_auto_add,
                tr(
                    "Neu installierte Spiele automatisch zu Steam hinzufügen (Steam Deck / Gaming-Linux)",
                    "Add newly installed games to Steam automatically (Steam Deck / gaming Linux)",
                ),
            ).changed();

            if cfg!(target_os = "linux") {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                let busy = self.busy.contains("umu");
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("umu-launcher").font(theme::font_semi(13.0)).color(theme::TEXT));
                        let status = match gachahub_core::umu::find() {
                            Some(p) => format!("{} {}", tr("✔ vorhanden:", "✔ available:"), p.display()),
                            None => tr(
                                "nicht installiert – wird beim ersten Spielstart automatisch geladen",
                                "not installed – downloaded automatically on the first game start",
                            )
                            .to_string(),
                        };
                        ui.label(RichText::new(status).font(theme::font(11.5)).color(theme::MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if busy {
                            tr("Lädt…", "Downloading…")
                        } else {
                            tr("⬇  Jetzt laden", "⬇  Download now")
                        };
                        if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                            self.install_umu();
                        }
                    });
                });
            }
        });
        changed
    }
}

//! "Move game": move an installation to another folder or drive.

use crate::{
    app::{GachaHubApp, ToastKind},
    backend::{Msg, PickTarget},
    i18n::tr,
    theme,
};
use eframe::egui::{self, Color32, RichText, Stroke};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
};

/// Open "Move game" dialog.
#[derive(Debug, Clone)]
pub struct MoveDialog {
    pub game_id: String,
    pub source: PathBuf,
    pub target: PathBuf,
    /// (size in bytes, free space on the target drive) once measured.
    pub info: Option<(u64, Option<u64>)>,
}

/// A running move: progress and its cancel flag.
pub struct MoveJob {
    pub done: u64,
    pub total: u64,
    pub cancel: Arc<AtomicBool>,
}

impl GachaHubApp {
    /// Why this game cannot be moved right now (None = it can).
    pub fn move_blocker(&self, game_id: &str) -> Option<&'static str> {
        if self.is_steam_game(game_id) {
            return Some(tr(
                "Steam-Spiele verschiebst du in Steam: Eigenschaften → Installierte Dateien → Installationsordner verschieben.",
                "Move Steam games in Steam: Properties → Installed Files → Move install folder.",
            ));
        }
        if self.running.contains_key(game_id) {
            return Some(tr("Beende zuerst das Spiel.", "Close the game first."));
        }
        if self.job_for(game_id).is_some_and(|j| {
            !matches!(
                j.phase.as_str(),
                "ready" | "error" | "cancelled" | "downloaded"
            )
        }) {
            return Some(tr(
                "Warte, bis der Download fertig ist.",
                "Wait until the download has finished.",
            ));
        }
        if self.moving.contains_key(game_id) {
            return Some(tr("Wird bereits verschoben.", "Already being moved."));
        }
        None
    }

    /// Menu action: ask for the new folder.
    pub fn pick_move_target(&mut self, game_id: &str) {
        if let Some(reason) = self.move_blocker(game_id) {
            self.toast(ToastKind::Info, reason);
            return;
        }
        let name = self
            .game(game_id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        self.backend.pick_folder(
            PickTarget::MoveGame(game_id.to_string()),
            &format!(
                "{name}: {}",
                tr(
                    "Neuen Speicherort wählen (z. B. andere SSD)",
                    "choose new location (e.g. another SSD)"
                )
            ),
        );
    }

    /// Folder chosen → open the confirmation dialog and measure size/free space.
    pub fn on_move_target(&mut self, game_id: &str, parent: PathBuf) {
        let source = gachahub_core::expand_user(&self.cfg.resolved(game_id).install_path);
        let target = match gachahub_core::mover::destination(&source, &parent)
            .and_then(|t| gachahub_core::mover::check(&source, &t).map(|_| t))
        {
            Ok(t) => t,
            Err(e) => {
                self.toast(ToastKind::Error, e);
                return;
            }
        };
        self.move_dialog = Some(MoveDialog {
            game_id: game_id.to_string(),
            source: source.clone(),
            target: target.clone(),
            info: None,
        });
        let gid = game_id.to_string();
        self.backend.blocking(move || {
            let (size, _) = gachahub_core::mover::folder_size(&source);
            Msg::MoveInfo(gid, size, gachahub_core::mover::free_space(&target))
        });
    }

    fn start_move(&mut self, dialog: MoveDialog) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.moving.insert(
            dialog.game_id.clone(),
            MoveJob {
                done: 0,
                total: dialog.info.map(|i| i.0).unwrap_or(0),
                cancel: cancel.clone(),
            },
        );
        let sender = self.backend.sender();
        self.backend.blocking(move || {
            let gid = dialog.game_id.clone();
            let progress_sender = sender.clone();
            let progress_gid = gid.clone();
            let last = std::sync::Mutex::new(std::time::Instant::now());
            let res =
                gachahub_core::mover::move_dir(&dialog.source, &dialog.target, &cancel, &|d, t| {
                    let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
                    if l.elapsed().as_millis() > 200 || d == t {
                        *l = std::time::Instant::now();
                        progress_sender.send(Msg::MoveProgress(progress_gid.clone(), d, t));
                    }
                });
            Msg::Moved(gid, dialog.source, res.map(|_| dialog.target))
        });
    }

    pub fn cancel_move(&mut self, game_id: &str) {
        if let Some(job) = self.moving.get(game_id) {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Move finished: point every stored path at the new folder.
    pub fn on_moved(&mut self, game_id: &str, old: PathBuf, res: Result<PathBuf, String>) {
        self.moving.remove(game_id);
        let new = match res {
            Ok(p) => p,
            Err(e) if e == "cancelled" => {
                self.toast(
                    ToastKind::Info,
                    tr(
                        "Verschieben abgebrochen – das Spiel blieb am alten Ort.",
                        "Move cancelled – the game stayed where it was.",
                    ),
                );
                return;
            }
            Err(e) => {
                self.toast(
                    ToastKind::Error,
                    format!("{}: {e}", tr("Verschieben fehlgeschlagen", "Move failed")),
                );
                return;
            }
        };
        let rebase = |p: &Option<String>| {
            p.as_deref()
                .and_then(|p| gachahub_core::mover::rebase(p, &old, &new))
        };
        let gs = self.cfg.game_mut(game_id);
        gs.install_path = Some(new.to_string_lossy().into_owned());
        if let Some(p) = rebase(&gs.executable_path) {
            gs.executable_path = Some(p);
        }
        if let Some(p) = rebase(&gs.mod_library_path) {
            gs.mod_library_path = Some(p);
        }
        if let Some(p) = rebase(&gs.active_mods_path) {
            gs.active_mods_path = Some(p);
        }
        self.dirty_now();
        self.exe_icon_source.remove(game_id);
        self.refresh_installed_versions();
        let name = self
            .game(game_id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        self.toast(
            ToastKind::Success,
            format!(
                "{name} {} {}",
                tr("verschoben nach", "moved to"),
                new.display()
            ),
        );
    }

    /// Confirmation dialog.
    pub fn move_modal(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.move_dialog.clone() else {
            return;
        };
        let name = self
            .game(&dialog.game_id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let mut start = false;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique(("move", dialog.game_id.as_str())))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_RAISED)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(22)
                    .inner_margin(26),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(
                    RichText::new(tr("SPIEL VERSCHIEBEN", "MOVE GAME"))
                        .font(theme::font_heavy(10.5))
                        .color(theme::BRAND)
                        .extra_letter_spacing(2.0),
                );
                ui.label(RichText::new(&name).font(theme::font_heavy(22.0)).color(theme::TEXT));
                ui.add_space(10.0);
                ui.label(RichText::new(tr("Von", "From")).color(theme::MUTED));
                ui.label(RichText::new(dialog.source.display().to_string()).color(theme::TEXT));
                ui.add_space(4.0);
                ui.label(RichText::new(tr("Nach", "To")).color(theme::MUTED));
                ui.label(RichText::new(dialog.target.display().to_string()).color(theme::TEXT));
                ui.add_space(10.0);
                let enough = match dialog.info {
                    None => {
                        ui.label(RichText::new(tr("Größe wird ermittelt…", "Measuring size…")).color(theme::MUTED));
                        false
                    }
                    Some((size, free)) => {
                        ui.label(format!("{}: {}", tr("Größe", "Size"), theme::fmt_bytes(size)));
                        match free {
                            Some(free) => {
                                ui.label(format!("{}: {}", tr("Frei auf dem Ziel", "Free on target"), theme::fmt_bytes(free)));
                                if free < size {
                                    ui.label(
                                        RichText::new(tr(
                                            "⚠ Auf dem Ziel ist nicht genug Platz (gilt nur, wenn es ein anderes Laufwerk ist).",
                                            "⚠ Not enough space on the target (only matters if it is a different drive).",
                                        ))
                                        .color(theme::WARN),
                                    );
                                }
                            }
                            None => {
                                ui.label(RichText::new(tr("Freier Platz unbekannt", "Free space unknown")).color(theme::MUTED));
                            }
                        }
                        true
                    }
                };
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        "Auf demselben Laufwerk geht das sofort. Auf ein anderes Laufwerk wird alles kopiert und geprüft – erst danach wird der alte Ordner gelöscht. Bei Abbruch oder Fehler bleibt das Spiel am alten Ort.",
                        "On the same drive this is instant. To another drive everything is copied and checked – only then is the old folder deleted. If cancelled or something fails, the game stays where it was.",
                    ))
                    .font(theme::font(11.5))
                    .color(theme::MUTED),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(enough, egui::Button::new(tr("📦  Verschieben", "📦  Move")))
                        .clicked()
                    {
                        start = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        if modal.should_close() || close {
            self.move_dialog = None;
        }
        if start {
            self.move_dialog = None;
            if let Some(reason) = self.move_blocker(&dialog.game_id) {
                self.toast(ToastKind::Info, reason);
            } else {
                self.start_move(dialog);
            }
        }
    }
}

//! "Where should the game go?" dialog shown before a fresh install.

use crate::{
    app::GachaHubApp,
    backend::{Msg, PickTarget},
    i18n::tr,
    theme,
};
use eframe::egui::{self, Color32, RichText, Stroke};
use gachahub_core::download_manager::JobKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct InstallDialog {
    pub game_id: String,
    /// Folder the game will be installed into.
    pub path: String,
    /// Free space on that drive (None = unknown / not measured yet).
    pub free: Option<u64>,
    /// Use the parent folder as default for future installs.
    pub remember: bool,
}

/// Folder name used below a chosen location (`…/Games/genshin`).
fn folder_name(path: &str, game_id: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| game_id.to_string())
}

impl GachaHubApp {
    /// Open the dialog with the game's current (or default) install folder.
    pub fn open_install_dialog(&mut self, game_id: &str) {
        let path = gachahub_core::expand_user(&self.cfg.resolved(game_id).install_path)
            .to_string_lossy()
            .into_owned();
        self.install_dialog = Some(InstallDialog {
            game_id: game_id.to_string(),
            path: path.clone(),
            free: None,
            remember: false,
        });
        self.measure_install_free(game_id, path);
    }

    fn measure_install_free(&self, game_id: &str, path: String) {
        let gid = game_id.to_string();
        self.backend.blocking(move || {
            let free = gachahub_core::mover::free_space(Path::new(&path));
            Msg::InstallFree(gid, path, free)
        });
    }

    /// A location was picked with the folder dialog: install into `<picked>/<game folder>`.
    pub fn on_install_location(&mut self, game_id: &str, picked: PathBuf) {
        let Some(d) = self
            .install_dialog
            .as_mut()
            .filter(|d| d.game_id == game_id)
        else {
            return;
        };
        let name = folder_name(&d.path, game_id);
        // picking the game folder itself (or an existing install) keeps it as is
        let picked_name = picked.file_name().map(|n| n.to_string_lossy().into_owned());
        let path = if picked_name.as_deref() == Some(name.as_str()) {
            picked
        } else {
            picked.join(&name)
        };
        d.path = path.to_string_lossy().into_owned();
        d.free = None;
        let p = d.path.clone();
        self.measure_install_free(game_id, p);
    }

    pub fn on_install_free(&mut self, game_id: &str, path: String, free: Option<u64>) {
        if let Some(d) = self
            .install_dialog
            .as_mut()
            .filter(|d| d.game_id == game_id && d.path == path)
        {
            d.free = free;
        }
    }

    pub fn install_modal(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.install_dialog.clone() else {
            return;
        };
        let Some(game) = self.game(&d.game_id).cloned() else {
            self.install_dialog = None;
            return;
        };
        let (accent, _) = Self::accents(&game);
        let mut install = false;
        let mut close = false;
        let mut browse = false;
        let mut path_edited = false;
        let modal = egui::Modal::new(egui::Id::unique(("install-dialog", d.game_id.as_str())))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_RAISED)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(22)
                    .inner_margin(26),
            )
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.label(
                    RichText::new(tr("INSTALLIEREN", "INSTALL"))
                        .font(theme::font_heavy(10.5))
                        .color(accent)
                        .extra_letter_spacing(2.0),
                );
                ui.label(
                    RichText::new(&game.name)
                        .font(theme::font_heavy(22.0))
                        .color(theme::TEXT),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new(tr("Installationsordner", "Install folder"))
                        .font(theme::font_semi(12.0))
                        .color(theme::TEXT_DIM),
                );
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut d.path)
                            .desired_width(ui.available_width() - 110.0),
                    );
                    path_edited = edit.changed();
                    if ui.button(tr("📁  Ändern…", "📁  Change…")).clicked() {
                        browse = true;
                    }
                });
                ui.add_space(4.0);
                let free_text = match d.free {
                    Some(f) => format!(
                        "{}: {}",
                        tr("Frei auf diesem Laufwerk", "Free on this drive"),
                        theme::fmt_bytes(f)
                    ),
                    None => tr("Freier Platz wird ermittelt…", "Checking free space…").to_string(),
                };
                ui.label(
                    RichText::new(free_text)
                        .font(theme::font(11.5))
                        .color(theme::MUTED),
                );
                if let Some(f) = d.free {
                    let need_gb = game.install_size_gb.unwrap_or(30) as u64;
                    if f < need_gb * 1_000_000_000 {
                        let text = if game.install_size_gb.is_some() {
                            format!(
                                "{} {need_gb} GB.",
                                tr(
                                    "⚠ Zu wenig Platz – dieses Spiel braucht beim Installieren etwa",
                                    "⚠ Not enough space – this game needs about",
                                )
                            )
                        } else {
                            tr(
                                "⚠ Wenig Platz – die meisten Gacha-Spiele brauchen 30–100 GB.",
                                "⚠ Low space – most gacha games need 30–100 GB.",
                            )
                            .to_string()
                        };
                        ui.label(RichText::new(text).font(theme::font(11.5)).color(theme::WARN));
                    }
                }
                ui.add_space(8.0);
                ui.checkbox(
                    &mut d.remember,
                    tr(
                        "Diesen Speicherort auch für weitere Spiele verwenden",
                        "Use this location for other games too",
                    ),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let ok = !d.path.trim().is_empty();
                    if ui
                        .add_enabled(ok, egui::Button::new(tr("⬇  Installieren", "⬇  Install")))
                        .clicked()
                    {
                        install = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        if path_edited {
            d.free = None;
            self.measure_install_free(&d.game_id, d.path.clone());
        }
        if browse {
            self.backend.pick_folder(
                PickTarget::InstallLocation(d.game_id.clone()),
                &format!(
                    "{}: {}",
                    game.name,
                    tr("Speicherort wählen", "choose location")
                ),
            );
        }
        if modal.should_close() || close {
            self.install_dialog = None;
            return;
        }
        if install {
            self.install_dialog = None;
            let path = d.path.trim().to_string();
            if d.remember {
                if let Some(parent) = Path::new(&path).parent() {
                    self.cfg.global.default_install_path = parent.to_string_lossy().into_owned();
                }
            }
            self.cfg.game_mut(&d.game_id).install_path = Some(path);
            self.dirty_now();
            self.start_job(&d.game_id, JobKind::Install);
            return;
        }
        self.install_dialog = Some(d);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn folder_names() {
        assert_eq!(
            super::folder_name("/games/GachaHub/Games/genshin", "x"),
            "genshin"
        );
        assert_eq!(super::folder_name("", "zzz"), "zzz");
    }
}

//! App side of controller navigation: switch game/page, primary action,
//! focus ring and the button hint bar.

use crate::{
    app::{GachaHubApp, Section, ToastKind},
    gamepad::Action,
    i18n::tr,
    theme,
};
use eframe::egui::{self, Align2, Color32, CornerRadius, Stroke, StrokeKind};

/// Show the focus ring this long after the last controller input.
const RING_SECS: f64 = 12.0;

const PAGES: [Section; 5] = [
    Section::Game,
    Section::Downloads,
    Section::Mods,
    Section::Runners,
    Section::Settings,
];

impl GachaHubApp {
    fn any_dialog_open(&self) -> bool {
        self.catalog_open
            || self.edition_picker.is_some()
            || self.move_dialog.is_some()
            || self.install_dialog.is_some()
            || self.uninstall_confirm.is_some()
    }

    /// Actions egui does not handle itself (see `gamepad::apply`).
    pub fn handle_gamepad_actions(&mut self, ctx: &egui::Context) {
        let actions = std::mem::take(&mut self.gamepad_pending);
        for a in actions {
            if !matches!(a, Action::Connected(_)) {
                self.gamepad_used_at = self.now;
            }
            match a {
                Action::Connected(true) => {
                    if !self.gamepad_connected {
                        self.toast(
                            ToastKind::Info,
                            tr("🎮 Controller verbunden", "🎮 Controller connected"),
                        );
                    }
                    self.gamepad_connected = true;
                }
                Action::Connected(false) => self.gamepad_connected = false,
                Action::PrevGame | Action::NextGame if !self.any_dialog_open() => {
                    let lib = self.cfg.library.clone();
                    if lib.is_empty() {
                        continue;
                    }
                    let i = lib
                        .iter()
                        .position(|g| *g == self.cfg.selected_game)
                        .unwrap_or(0);
                    let n = lib.len();
                    let j = if a == Action::NextGame {
                        (i + 1) % n
                    } else {
                        (i + n - 1) % n
                    };
                    self.select_game(&lib[j]);
                    ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
                }
                Action::PrevPage | Action::NextPage if !self.any_dialog_open() => {
                    let i = PAGES.iter().position(|s| *s == self.section).unwrap_or(0);
                    let n = PAGES.len();
                    let j = if a == Action::NextPage {
                        (i + 1) % n
                    } else {
                        (i + n - 1) % n
                    };
                    self.section = PAGES[j];
                    ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
                }
                Action::Primary if !self.any_dialog_open() => {
                    if self.section == Section::Game {
                        self.gamepad_primary = true;
                    } else {
                        self.section = Section::Game;
                    }
                }
                Action::Catalog => self.catalog_open = !self.catalog_open,
                // Ⓑ outside of dialogs: back to the game page (Escape closes dialogs itself)
                Action::Back if !self.any_dialog_open() && self.section != Section::Game => {
                    self.section = Section::Game;
                }
                _ => {}
            }
        }
    }

    /// Ring around the focused widget while the controller is in use.
    pub fn paint_focus_ring(&self, ctx: &egui::Context) {
        if self.now - self.gamepad_used_at > RING_SECS {
            return;
        }
        let Some(id) = ctx.memory(|m| m.focused()) else {
            return;
        };
        let Some(resp) = ctx.read_response(id) else {
            return;
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("gamepad-focus"),
        ));
        let r = resp.rect.expand(3.0);
        painter.rect_stroke(
            r,
            CornerRadius::same(10),
            Stroke::new(2.5, theme::BRAND),
            StrokeKind::Outside,
        );
        painter.rect_stroke(
            r.expand(3.0),
            CornerRadius::same(13),
            Stroke::new(4.0, theme::alpha(theme::BRAND, 0.18)),
            StrokeKind::Outside,
        );
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(RING_SECS));
    }

    /// Button legend in the bottom-right corner while a controller is connected.
    pub fn gamepad_hints(&self, ctx: &egui::Context) {
        if !self.gamepad_connected {
            return;
        }
        let hints = [
            ("Ⓐ", tr("Auswählen", "Select")),
            ("Ⓑ", tr("Zurück", "Back")),
            ("Ⓨ", tr("Spielen", "Play")),
            ("Ⓧ", tr("Spiele", "Games")),
            ("LB/RB", tr("Spiel", "Game")),
            ("LT/RT", tr("Seite", "Page")),
        ];
        let text = hints
            .iter()
            .map(|(b, t)| format!("{b} {t}"))
            .collect::<Vec<_>>()
            .join("    ");
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("gamepad-hints"),
        ));
        let galley = painter.layout_no_wrap(text, theme::font_semi(11.5), theme::TEXT_DIM);
        let size = galley.size() + egui::vec2(24.0, 12.0);
        let rect =
            egui::Rect::from_min_size(screen.right_bottom() - size - egui::vec2(14.0, 12.0), size);
        painter.rect_filled(rect, CornerRadius::same(10), Color32::from_black_alpha(170));
        painter.galley(rect.center() - galley.size() / 2.0, galley, theme::TEXT_DIM);
        let _ = Align2::CENTER_CENTER;
    }
}

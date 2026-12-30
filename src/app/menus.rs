//! The menu bar and the list of keyboard shortcuts.

use super::{App, Tab};
use crate::settings::MODES;
use crate::theme::{self, BAR, MUTED};
use crate::win::Mode;
use eframe::egui::{self, Button, Frame, Margin, Ui};

enum Do {
    Capture(Mode),
    Copy,
    Save { ask: bool },
    Preferences(Tab),
    Tray,
    Quit,
    Undo,
    Redo,
    Delete,
    Reopen,
    Fit,
    RealSize,
    Help,
    Check,
    Update,
}

fn item(ui: &mut Ui, on: bool, name: &str, keys: &str) -> bool {
    let keys = if name == "Area" || name == "Window" || name == "Full screen" { keys.to_owned() } else { theme::keys(keys) };
    ui.add_enabled(on, Button::new(name).shortcut_text(egui::RichText::new(keys).color(MUTED))).clicked()
}

impl App {
    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
        let bar = Frame::NONE.fill(BAR).inner_margin(Margin { left: 8, right: 8, top: 3, bottom: 3 });
        let mut act = None;
        egui::TopBottomPanel::top("menus").frame(bar).show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
                act = self.menus(ui);
            });
        });
        match act {
            None => {}
            Some(Do::Capture(mode)) => self.begin(mode, false),
            Some(Do::Preferences(tab)) => self.open_prefs(tab),
            Some(Do::Help) => self.help = true,
            Some(Do::Tray) => self.to_tray(),
            Some(Do::Check) => crate::update::check_now(self.tx.clone(), ctx.clone()),
            Some(Do::Update) => self.update(ctx),
            Some(Do::Quit) => self.quit(ctx),
            Some(Do::Reopen) => self.reopen(),
            Some(other) => {
                let Some(e) = self.entries.get_mut(self.current) else { return };
                let id = e.id;
                match other {
                    Do::Undo => self.editor.undo(&mut e.doc, false),
                    Do::Redo => self.editor.undo(&mut e.doc, true),
                    Do::Delete => self.editor.delete(&mut e.doc),
                    Do::Fit => self.editor.reset_view(),
                    Do::RealSize => self.editor.real_size(ctx.pixels_per_point()),
                    Do::Copy => {
                        self.editor.settle(&mut e.doc);
                        self.copy(id);
                    }
                    Do::Save { ask } => {
                        self.editor.settle(&mut e.doc);
                        self.save(ctx, id, ask);
                    }
                    _ => {}
                }
            }
        }
    }

    fn menus(&self, ui: &mut Ui) -> Option<Do> {
        let mut act = None;
        let doc = self.entries.get(self.current).map(|e| &e.doc);
        let open = doc.is_some();
        let wide = |ui: &mut Ui| ui.set_min_width(230.0);
        ui.menu_button("File", |ui| {
            wide(ui);
            if self.settings.ask_where {
                if item(ui, open, "Save…", "Ctrl+S") {
                    act = Some(Do::Save { ask: true });
                }
            } else {
                if item(ui, open, "Save", "Ctrl+S") {
                    act = Some(Do::Save { ask: false });
                }
                if item(ui, open, "Save as…", "") {
                    act = Some(Do::Save { ask: true });
                }
            }
            ui.separator();
            if item(ui, true, "Preferences…", "Ctrl+,") {
                act = Some(Do::Preferences(Tab::General));
            }
            ui.separator();
            if self.background.as_ref().is_some_and(|b| b.has_tray()) && item(ui, true, "Hide in the tray", "") {
                act = Some(Do::Tray);
            }
            if item(ui, true, "Quit", "Ctrl+Q") {
                act = Some(Do::Quit);
            }
        });
        ui.menu_button("Edit", |ui| {
            wide(ui);
            if item(ui, doc.is_some_and(|d| d.can_undo()), "Undo", "Ctrl+Z") {
                act = Some(Do::Undo);
            }
            if item(ui, doc.is_some_and(|d| d.can_redo()), "Redo", "Ctrl+Y") {
                act = Some(Do::Redo);
            }
            ui.separator();
            if item(ui, open, "Copy picture", "Ctrl+C") {
                act = Some(Do::Copy);
            }
            if item(ui, open && self.editor.has_selection(), "Delete mark", "Del") {
                act = Some(Do::Delete);
            }
            ui.separator();
            if item(ui, self.closed.is_some(), "Bring back closed picture", "Ctrl+Shift+T") {
                act = Some(Do::Reopen);
            }
        });
        ui.menu_button("Capture", |ui| {
            wide(ui);
            for (i, name) in ["Area", "Window", "Full screen"].into_iter().enumerate() {
                let keys = self.key_text(i).unwrap_or_default();
                if item(ui, true, name, &keys) {
                    act = Some(Do::Capture(MODES[i]));
                }
            }
            ui.separator();
            if item(ui, true, "Change shortcuts…", "") {
                act = Some(Do::Preferences(Tab::Shortcuts));
            }
        });
        ui.menu_button("View", |ui| {
            wide(ui);
            if item(ui, open, "Fit in window", "") {
                act = Some(Do::Fit);
            }
            if item(ui, open, "Real size", "") {
                act = Some(Do::RealSize);
            }
        });
        ui.menu_button("Help", |ui| {
            wide(ui);
            if item(ui, true, "Keyboard shortcuts", "F1") {
                act = Some(Do::Help);
            }
            ui.separator();
            if item(ui, true, "Check for updates", "") {
                act = Some(Do::Check);
            }
            ui.add_enabled(false, Button::new(format!("SloppCrop {}", crate::update::THIS)));
        });
        if let Some(found) = &self.found {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.downloading {
                    ui.label(egui::RichText::new("Getting the update…").color(MUTED));
                } else if theme::accent_button(ui, &format!("Update to {}", found.version)).clicked() {
                    act = Some(Do::Update);
                }
            });
        }
        act
    }

    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help {
            return;
        }
        let r = super::prefs::dialog("help").show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(egui::RichText::new("Keyboard shortcuts").size(18.0));
            ui.add_space(8.0);
            let global = |i: usize| self.key_text(i).unwrap_or_else(|| "Not set".into());
            let rows = [
                ("Capture an area", global(0)),
                ("Capture a window", global(1)),
                ("Capture the full screen", global(2)),
                ("Copy, save", theme::keys("Ctrl+C, Ctrl+S")),
                ("Undo, redo", theme::keys("Ctrl+Z, Ctrl+Y")),
                ("Bring back the closed picture", theme::keys("Ctrl+Shift+T")),
                ("Straight lines, squares and circles", "Hold Shift".into()),
                ("Zoom", theme::keys("Ctrl+mouse wheel")),
                ("Move around when zoomed in", "Hold Space and drag".into()),
                ("Select, crop", "V, C".into()),
                ("Arrow, line, pen", "A, L, P".into()),
                ("Rectangle, filled, ellipse", "R, F, O".into()),
                ("Text, highlighter, number, hide details", "T, H, N, B".into()),
            ];
            egui::Grid::new("keys").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                for (what, keys) in rows {
                    ui.label(egui::RichText::new(what).color(MUTED));
                    ui.label(keys);
                    ui.end_row();
                }
            });
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.button("Close").clicked()).inner
        });
        if r.inner || r.should_close() {
            self.help = false;
        }
    }
}

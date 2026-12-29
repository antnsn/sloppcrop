//! Preferences.

use super::{App, Msg};
use crate::settings::{self, Heard};
use crate::theme::{self, ACCENT, BAR, EDGE, MUTED, RAISED, WARN};
use crate::win;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Stroke, Ui, vec2};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    General,
    Shortcuts,
    Saving,
}

pub(super) fn dialog(id: &str) -> egui::Modal {
    let frame = egui::Frame::NONE.fill(BAR).inner_margin(20).corner_radius(12).stroke(Stroke::new(1.0, EDGE));
    egui::Modal::new(egui::Id::new(id.to_owned())).frame(frame)
}

fn tick(ui: &mut Ui, on: &mut bool, text: &str, about: &str) -> bool {
    let changed = ui.scope(|ui| {
    let w = &mut ui.visuals_mut().widgets;
    for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        v.corner_radius = CornerRadius::same(4);
        v.bg_fill = RAISED;
        v.bg_stroke = Stroke::new(1.0, MUTED);
        v.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    }
    ui.checkbox(on, text).changed()
    }).inner;
    if !about.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.label(RichText::new(about).color(MUTED).size(12.5));
        });
    }
    ui.add_space(8.0);
    changed
}

fn choice(ui: &mut Ui, on: bool, name: &str) -> bool {
    let fill = if on { ACCENT } else { RAISED };
    ui.add(egui::Button::new(RichText::new(name).color(Color32::WHITE)).fill(fill)).clicked()
}

impl App {
    pub(super) fn open_prefs(&mut self, tab: Tab) {
        if let Some(e) = self.entries.get_mut(self.current) {
            self.editor.settle(&mut e.doc);
        }
        self.help = false;
        self.prefs = Some(tab);
    }

    pub(super) fn close_prefs(&mut self) {
        self.prefs = None;
        self.stop_recording();
    }

    fn stop_recording(&mut self) {
        if self.recording.take().is_some() {
            self.apply_keys();
        }
        self.record_note = "";
    }

    /// Hands the shortcuts to Windows.
    fn apply_keys(&mut self) {
        if let Some(b) = &self.background {
            b.set_keys(self.settings.keys);
        }
    }

    pub(super) fn keep_settings(&mut self) {
        if let Some(file) = &self.args.settings {
            if self.settings.save(file).is_err() {
                self.say("Your preferences couldn't be saved");
            }
        }
    }

    /// The shortcut as text, if there is one and Windows let us have it.
    pub(super) fn key_text(&self, i: usize) -> Option<String> {
        self.settings.keys[i].filter(|_| self.keys_ok[i]).map(|k| k.text())
    }

    pub(super) fn prefs_window(&mut self, ctx: &egui::Context) {
        let Some(mut tab) = self.prefs else { return };
        let before = self.settings.clone();
        let was_recording = self.recording.is_some();
        self.record(ctx);
        let mut done = false;
        let r = dialog("preferences").show(ctx, |ui| {
            ui.set_width(540.0);
            ui.label(RichText::new("Preferences").size(20.0));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (t, name) in [(Tab::General, "General"), (Tab::Shortcuts, "Shortcuts"), (Tab::Saving, "Capture and save")] {
                    if choice(ui, tab == t, name) {
                        tab = t;
                        self.stop_recording();
                    }
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(vec2(540.0, 270.0), Layout::top_down(Align::Min), |ui| {
                ui.set_min_height(270.0);
                match tab {
                    Tab::General => self.general(ui),
                    Tab::Shortcuts => self.shortcut_rows(ui),
                    Tab::Saving => self.saving_options(ui),
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                done = theme::accent_button(ui, "Done").clicked();
            });
        });
        self.prefs = Some(tab);
        if self.settings != before {
            self.keep_settings();
        }
        // Esc while choosing a shortcut only stops choosing.
        if done || (r.should_close() && !was_recording) {
            self.close_prefs();
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        let mut on = self.autostart;
        if tick(ui, &mut on, if cfg!(windows) { "Start with Windows" } else { "Start when I sign in" }, "Opens out of the way when you sign in, so the shortcuts are always ready.") {
            if win::set_start_with_windows(win::USER, on) {
                self.autostart = on;
            } else {
                self.say("The system didn't allow that change");
            }
        }
        if tick(ui, &mut self.settings.look_for_updates, "Look for new versions once a day", "Asks GitHub, and sends nothing about you or your pictures.") {
            self.look_for_updates.store(self.settings.look_for_updates, std::sync::atomic::Ordering::Relaxed);
        }
        if !self.background.as_ref().is_none_or(|b| b.has_tray()) {
            ui.label(RichText::new("This desktop has no tray, so the app stays in the taskbar when minimized.").color(MUTED));
            return;
        }
        let s = &mut self.settings;
        tick(ui, &mut s.minimize_to_tray, "Hide in the tray when minimized", "The icon by the clock brings it back. The shortcuts keep working.");
        tick(ui, &mut s.close_to_tray, "Keep running in the tray when the window is closed", "Use Quit in the File menu or on the tray icon to stop it.");
    }

    fn shortcut_rows(&mut self, ui: &mut Ui) {
        if !win::own_shortcuts() {
            ui.label("Your desktop (Wayland) hands out shortcuts itself.");
            ui.add_space(6.0);
            ui.label(RichText::new("Open the keyboard settings, add a custom shortcut for each of these commands and pick the keys there:").color(MUTED));
            ui.add_space(8.0);
            let exe = std::env::current_exe().map(|e| e.display().to_string()).unwrap_or_else(|_| "sloppcrop".into());
            for what in ["area", "window", "full"] {
                let line = format!("\"{exe}\" --capture {what}");
                ui.horizontal(|ui| {
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(line.clone());
                    }
                    ui.add(egui::Label::new(RichText::new(&line).monospace().size(12.0)).truncate());
                });
            }
            return;
        }
        ui.label(RichText::new("These work in any program. Click one, then press the keys you want.").color(MUTED));
        ui.add_space(10.0);
        for (i, name) in ["Capture an area", "Capture a window", "Capture the full screen"].into_iter().enumerate() {
            let active = self.recording == Some(i);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(180.0, 32.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(180.0);
                    ui.label(name);
                });
                let text = match self.settings.keys[i] {
                    _ if active => "Press the keys…".to_owned(),
                    Some(k) => k.text(),
                    None => "Not set".into(),
                };
                let edge = if active { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, EDGE) };
                if ui.add(egui::Button::new(text).min_size(vec2(210.0, 32.0)).fill(RAISED).stroke(edge)).clicked() {
                    if active {
                        self.stop_recording();
                    } else {
                        self.start_recording(i);
                    }
                }
                if self.settings.keys[i].is_some() && !active && ui.button("Remove").clicked() {
                    self.settings.keys[i] = None;
                    self.apply_keys();
                }
            });
            let (note, color) = if active {
                if self.record_note.is_empty() { ("Esc to cancel", MUTED) } else { (self.record_note, WARN) }
            } else if self.settings.keys[i].is_some() && !self.keys_ok[i] && self.recording.is_none() {
                ("Another program already uses this one. Choose different keys.", WARN)
            } else {
                ("", MUTED)
            };
            ui.horizontal(|ui| {
                ui.add_space(184.0);
                ui.label(RichText::new(note).color(color).size(12.5));
            });
            ui.add_space(4.0);
        }
        if ui.button("Reset shortcuts").clicked() {
            self.recording = None;
            self.settings.keys = settings::default_keys();
            self.apply_keys();
        }
    }

    pub(super) fn start_recording(&mut self, i: usize) {
        self.recording = Some(i);
        self.record_note = "";
        // Let go of the current ones, so they can be pressed here too.
        if let Some(b) = &self.background {
            b.set_keys([None; 3]);
        }
        if self.args.settings.is_some() {
            win::forget_key_presses();
        }
    }

    /// While a shortcut is being chosen, looks at which keys are held down.
    fn record(&mut self, ctx: &egui::Context) {
        let Some(i) = self.recording else { return };
        if self.args.settings.is_none() {
            return; // A demo or a test: the real keyboard is not ours to read.
        }
        if !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            self.stop_recording();
            return;
        }
        let held = win::keys_held(ctx);
        self.heard(i, settings::listen(|k| held.contains(&k)));
        ctx.request_repaint_after(Duration::from_millis(10));
    }

    pub(super) fn heard(&mut self, i: usize, what: Heard) {
        match what {
            Heard::Nothing => {}
            Heard::Cancel => self.stop_recording(),
            Heard::Unsafe => self.record_note = if cfg!(target_os = "macos") { "Hold Ctrl, Option or Cmd as well" } else { "Hold Ctrl or Alt as well" },
            Heard::Keys(k) => {
                // One combination can only do one thing.
                for (n, other) in self.settings.keys.iter_mut().enumerate() {
                    if n != i && *other == Some(k) {
                        *other = None;
                    }
                }
                self.settings.keys[i] = Some(k);
                self.stop_recording();
            }
        }
    }

    fn saving_options(&mut self, ui: &mut Ui) {
        let s = &mut self.settings;
        tick(ui, &mut s.copy_at_once, "Copy by itself", "Every new screenshot, and again when you change it. Always ready to paste.");
        tick(ui, &mut s.open_editor, "Open the editor after a shortcut", "Instead of the small preview in the corner.");
        tick(ui, &mut s.ask_where, "Ask where to save each time", "");
        ui.horizontal(|ui| {
            ui.label("Folder");
            let path = s.folder.display().to_string();
            let shown = if path.chars().count() > 48 {
                format!("…{}", path.chars().skip(path.chars().count() - 47).collect::<String>())
            } else {
                path.clone()
            };
            ui.label(RichText::new(shown).color(MUTED)).on_hover_text(&path);
            if ui.add_enabled(!self.saving, egui::Button::new("Change…")).clicked() {
                self.saving = true;
                let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                // Opened here because a Mac wants dialogs on the main thread; waited for elsewhere.
                let dialog = rfd::AsyncFileDialog::new().set_title("Folder for screenshots").set_directory(path).pick_folder();
                std::thread::spawn(move || {
                    let picked = pollster::block_on(dialog).map(|f| f.path().to_path_buf());
                    let _ = tx.send(Msg::Folder(picked));
                    ctx.request_repaint();
                });
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Save as");
            for (jpeg, name) in [(false, "PNG"), (true, "JPEG")] {
                if choice(ui, self.settings.jpeg == jpeg, name) {
                    self.settings.jpeg = jpeg;
                }
            }
            ui.label(RichText::new(if self.settings.jpeg { "Smaller files" } else { "Sharpest" }).color(MUTED));
        });
    }
}

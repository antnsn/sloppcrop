//! Asks for permission to see the screen, where the system wants that (Mac).

use super::App;
use crate::theme::{self, MUTED};
use crate::win;
use eframe::egui::{self, Align, Layout, RichText};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Allowed, or not asked about right now.
    Quiet,
    /// Our window explains what is needed.
    Explain,
    /// macOS has been told to ask.
    Asked,
}

impl App {
    /// False if a capture would only show the wallpaper; then the window explains what to do.
    pub(super) fn may_capture(&mut self) -> bool {
        if (self.args.demo.is_some() && !self.live()) || win::may_capture() {
            return true;
        }
        if self.access == Access::Quiet {
            self.access = Access::Explain;
        }
        false
    }

    pub(super) fn access_window(&mut self, ctx: &egui::Context) {
        if self.access == Access::Quiet {
            return;
        }
        if self.args.demo.is_none() && win::may_capture() {
            self.access = Access::Quiet;
            self.say("All set. Take a screenshot");
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let asked = self.access == Access::Asked;
        let (mut later, mut main, mut settings) = (false, false, false);
        let r = super::prefs::dialog("access").show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new("SloppCrop needs permission to see the screen").size(18.0));
            ui.add_space(8.0);
            ui.label("Without it, macOS hides every window from us and your screenshots show only the wallpaper.");
            ui.add_space(10.0);
            for step in [
                "1.  Press Allow, then Open System Settings when macOS asks.",
                "2.  Turn on SloppCrop under Screen Recording.",
                "3.  Choose Quit & Reopen, or press Restart here.",
            ] {
                ui.label(step);
            }
            ui.add_space(10.0);
            ui.label(RichText::new("Allowed it before? macOS forgets it when the app is updated, because the app isn't signed.").color(MUTED).size(12.5));
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                main = theme::accent_button(ui, if asked { "Restart" } else { "Allow" }).clicked();
                settings = asked && ui.button("Open System Settings").clicked();
                later = ui.button("Not now").clicked();
            });
        });
        if settings {
            win::open_capture_settings();
        } else if main && asked {
            // Marks that aren't saved are asked about first, as always.
            if self.unsaved() == 0 {
                win::start_again();
            }
            self.access = Access::Quiet;
            self.quit(ctx);
        } else if main {
            win::ask_to_capture();
            self.access = Access::Asked;
        } else if later || r.should_close() {
            self.access = Access::Quiet;
        }
    }
}

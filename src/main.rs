#![windows_subsystem = "windows"]

mod annot;
mod app;
mod demo;
mod editor;
mod overlay;
mod settings;
mod theme;
#[cfg(windows)]
mod tray;
#[cfg(unix)]
mod unix;
mod update;
mod win;
#[cfg(test)]
mod tests;

use eframe::egui;
use std::path::PathBuf;

/// `--screenshot <file.png>` saves a picture of the window and exits.
/// `--demo <name>` starts on a made-up picture, to look at one part of the app.
#[derive(Default)]
pub struct Args {
    pub shot: Option<PathBuf>,
    pub demo: Option<String>,
    /// Started by Windows at sign-in: stay out of the way.
    pub minimized: bool,
    /// `--capture area|window|full`: take a screenshot, in the running copy if there is one.
    pub capture: Option<win::Mode>,
    /// Where preferences are kept. None (checks and tests) leaves the person's own alone.
    pub settings: Option<PathBuf>,
}

fn main() -> eframe::Result {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--screenshot" => args.shot = it.next().map(PathBuf::from),
            "--demo" => args.demo = it.next(),
            "--minimized" => args.minimized = true,
            // For installers: closes the running copy, if any.
            "--quit" => {
                win::already_running("quit");
                return Ok(());
            }
            "--capture" => {
                args.capture = match it.next().as_deref() {
                    Some("window") => Some(win::Mode::Window),
                    Some("full") => Some(win::Mode::Full),
                    _ => Some(win::Mode::Area),
                }
            }
            _ => {}
        }
    }
    if args.shot.is_none() && args.demo.is_none() {
        let what = match args.capture {
            Some(win::Mode::Area) => "area",
            Some(win::Mode::Window) => "window",
            Some(win::Mode::Full) => "full",
            None if args.minimized => "",
            None => "show",
        };
        if win::already_running(what) {
            return Ok(());
        }
        args.settings = settings::Settings::file();
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app::TITLE)
        .with_icon(demo::app_icon())
        .with_inner_size([1160.0, 760.0])
        .with_min_inner_size([980.0, 560.0]);
    if args.minimized {
        viewport = viewport.with_active(false);
    }
    if args.shot.is_some() {
        viewport = viewport.with_active(false);
        if cfg!(windows) {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let mut options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    #[cfg(target_os = "macos")]
    if args.shot.is_some() || args.minimized {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    options.persist_window = false;
    // Windows never shows half-drawn windows anyway, and waiting for the display in every window we draw adds up.
    options.vsync = !cfg!(windows);
    eframe::run_native(app::TITLE, options, Box::new(|cc| Ok(Box::new(app::App::new(cc, args)))))
}

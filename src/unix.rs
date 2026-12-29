//! What Mac and Linux have in common: one running copy, starting at sign-in, reading a new shortcut.

use crate::app::Msg;
use crate::settings::{ALT, CTRL, MODES, SHIFT, WIN};
use eframe::egui::{self, Event, Key, ViewportCommand, ViewportId, pos2};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::win::PxRect;

fn socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join("sloppcrop.sock")
}

/// Whether the app is already running; if so it is told what to do (`show`, `area`, `window`, `full`, `quit`).
pub fn already_running(what: &str) -> bool {
    match UnixStream::connect(socket()) {
        Ok(mut s) => s.write_all(what.as_bytes()).is_ok(),
        Err(_) => false,
    }
}

/// Listens for other copies being started.
pub fn listen_for_copies(ctx: egui::Context, tx: Sender<Msg>) {
    let path = socket();
    if UnixStream::connect(&path).is_ok() {
        return; // Another copy has it.
    }
    let _ = std::fs::remove_file(&path); // Left over from a crash.
    let Ok(listener) = UnixListener::bind(&path) else { return };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut what = String::new();
            let _ = stream.take(16).read_to_string(&mut what);
            let msg = match what.as_str() {
                "show" => Msg::Show,
                "area" => Msg::Shortcut(MODES[0]),
                "window" => Msg::Shortcut(MODES[1]),
                "full" => Msg::Shortcut(MODES[2]),
                "quit" => Msg::Quit,
                _ => continue,
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        }
    });
}

/// Where preferences and start-at-sign-in files belong.
pub const USER: Option<&Path> = None;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn sign_in_file(root: Option<&Path>) -> PathBuf {
    let root = root.map(Path::to_path_buf).unwrap_or_else(home);
    if cfg!(target_os = "macos") {
        root.join("Library/LaunchAgents/local.sloppcrop.plist")
    } else {
        root.join(".config/autostart/sloppcrop.desktop")
    }
}

fn sign_in_text() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.to_str()?;
    Some(if cfg!(target_os = "macos") {
        let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>local.sloppcrop</string>\n<key>ProgramArguments</key><array><string>{exe}</string><string>--minimized</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n"
        )
    } else {
        let exe = exe.replace('\\', "\\\\").replace('"', "\\\"");
        format!("[Desktop Entry]\nType=Application\nName=SloppCrop\nExec=\"{exe}\" --minimized\nTerminal=false\n")
    })
}

pub fn starts_with_windows(root: Option<&Path>) -> bool {
    std::fs::read_to_string(sign_in_file(root)).ok().is_some_and(|t| Some(t) == sign_in_text())
}

pub fn set_start_with_windows(root: Option<&Path>, on: bool) -> bool {
    let file = sign_in_file(root);
    if !on {
        return std::fs::remove_file(&file).is_ok() || !file.exists();
    }
    let Some(text) = sign_in_text() else { return false };
    file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(file, text).is_ok()
}

/// The keys pressed right now, as Windows key numbers.
pub fn keys_held(ctx: &egui::Context) -> Vec<u32> {
    ctx.input(|i| {
        let mut keys = vec![];
        for e in &i.events {
            if let Event::Key { key, physical_key, pressed: true, modifiers, .. } = e {
                // Letters go by what they say, the rest by where they sit (Shift+4 is still 4).
                let logical = number(*key);
                let letter = logical.filter(|k| (0x41..=0x5A).contains(k));
                keys.extend(letter.or(physical_key.and_then(number)).or(logical));
                for (on, k) in [(modifiers.alt, 0x12), (modifiers.ctrl, 0x11), (modifiers.shift, 0x10), (modifiers.mac_cmd, 0x5B)] {
                    if on {
                        keys.push(k);
                    }
                }
            }
        }
        keys
    })
}

pub fn forget_key_presses() {}

fn number(k: Key) -> Option<u32> {
    let table = [
        (Key::Escape, 0x1B),
        (Key::Space, 0x20),
        (Key::PageUp, 0x21),
        (Key::PageDown, 0x22),
        (Key::End, 0x23),
        (Key::Home, 0x24),
        (Key::ArrowLeft, 0x25),
        (Key::ArrowUp, 0x26),
        (Key::ArrowRight, 0x27),
        (Key::ArrowDown, 0x28),
        (Key::Insert, 0x2D),
        (Key::Delete, 0x2E),
        (Key::Semicolon, 0xBA),
        (Key::Equals, 0xBB),
        (Key::Comma, 0xBC),
        (Key::Minus, 0xBD),
        (Key::Period, 0xBE),
        (Key::Slash, 0xBF),
        (Key::Backtick, 0xC0),
        (Key::OpenBracket, 0xDB),
        (Key::Backslash, 0xDC),
        (Key::CloseBracket, 0xDD),
        (Key::Quote, 0xDE),
    ];
    if let Some(t) = table.iter().find(|t| t.0 == k) {
        return Some(t.1);
    }
    let name = k.name();
    match name.as_bytes() {
        [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => Some(*c as u32),
        [b'F', ..] => name[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n)).map(|n| 0x6F + n),
        _ => None,
    }
}

pub fn key_letter(key: u32) -> Option<char> {
    let all = [(0xBA, ';'), (0xBB, '='), (0xBC, ','), (0xBD, '-'), (0xBE, '.'), (0xBF, '/'), (0xC0, '`'), (0xDB, '['), (0xDC, '\\'), (0xDD, ']'), (0xDE, '\'')];
    all.iter().find(|k| k.0 == key).map(|k| k.1)
}

/// Modifier names in the order they are written.
pub fn modifiers(mods: u32) -> impl Iterator<Item = u32> {
    [CTRL, ALT, SHIFT, WIN].into_iter().filter(move |m| mods & m != 0)
}

// The app's windows, through egui.

pub fn is_minimized(ctx: &egui::Context, _: &str) -> bool {
    ctx.input(|i| i.viewport().minimized == Some(true))
}

pub fn minimize(ctx: &egui::Context, _: &str) -> bool {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(true));
    true
}

pub fn hide_in_tray(ctx: &egui::Context, _: &str) -> bool {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(false));
    true
}

pub fn show_window(ctx: &egui::Context, _: &str, activate: bool) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
    if activate {
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
    }
}

/// Moves the window being drawn. Its size is its own business.
pub fn place(ctx: &egui::Context, _: &str, to: PxRect, _: bool) -> bool {
    let at = pos2(to.x as f32, to.y as f32) / ctx.pixels_per_point();
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
    true
}

pub fn window_size(ctx: &egui::Context, _: &str) -> Option<(i32, i32)> {
    let size = ctx.screen_rect().size() * ctx.pixels_per_point();
    Some((size.x as i32, size.y as i32))
}

pub fn round_corners(_: &str) {}
pub fn focus(_: &str) {}

/// Local time from the system's own clock tool, which knows the time zone.
pub fn timestamp() -> String {
    let out = std::process::Command::new("date").arg("+%Y-%m-%d at %H.%M.%S").output();
    let text = out.ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_owned());
    text.filter(|t| !t.is_empty())
        .unwrap_or_else(|| std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs().to_string()).unwrap_or_default())
}

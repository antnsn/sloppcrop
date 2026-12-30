//! Mac: the screen, windows, shortcuts and menu bar icon.

use super::*;
pub use crate::unix::*;

use crate::app::Msg;
use crate::settings::{self, Hotkey, MODES};
use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2_app_kit::{NSApplication, NSEvent, NSScreen, NSWindow, NSWindowSharingType};
use objc2_foundation::{MainThreadMarker, NSPoint};
use std::cell::RefCell;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Not looked into here: always allow time for our windows to leave the picture.
pub fn on_screen() -> bool {
    true
}

pub fn reveal(_: &str) {}

pub fn frame_done() {}

pub const KEEP_PICKER: bool = false;

pub fn prepare_picker(_: &str, _: PxRect) -> bool {
    true
}

pub fn put_away_picker(_: &str) {}

/// How far the picker reaches below the display, in pixels.
pub const PICKER_EXTRA: i32 = 0;

pub const HIDE_FIRST: bool = false;

pub fn own_shortcuts() -> bool {
    true
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether we may see the screen. Without it a capture doesn't fail: it shows the wallpaper and nothing else.
pub fn may_capture() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Makes macOS ask, and puts us on its list.
pub fn ask_to_capture() {
    // A yes given to a copy with another signature (one built at home, say) doesn't count for this one,
    // yet still looks switched on in the list and keeps macOS from asking. Only our own is cleared.
    let _ = std::process::Command::new("/usr/bin/tccutil").args(["reset", "ScreenCapture", "dev.antnsn.sloppcrop"]).output();
    unsafe { CGRequestScreenCaptureAccess() };
}

pub fn open_capture_settings() {
    let page = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
    let _ = std::process::Command::new("/usr/bin/open").arg(page).spawn();
}

/// Starts the app again once this copy has closed.
pub fn start_again() {
    let Ok(exe) = std::env::current_exe() else { return };
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
    let Some(bundle) = bundle else { return };
    // Waits for this one to be gone, or `open` would only bring it to the front.
    let script = r#"n=0; while kill -0 "$1" 2>/dev/null && [ $n -lt 50 ]; do sleep 0.2; n=$((n+1)); done; /usr/bin/open "$2""#;
    let _ = std::process::Command::new("/bin/sh").args(["-c", script, "sh", &std::process::id().to_string()]).arg(bundle).spawn();
}

pub fn system_window_picker() -> Option<Result<RgbaImage, String>> {
    None
}

/// The pointer, measured from the top left of the main display.
fn pointer() -> NSPoint {
    let p = unsafe { NSEvent::mouseLocation() };
    let height = MainThreadMarker::new().and_then(|m| NSScreen::screens(m).iter().next().map(|s| s.frame().size.height));
    NSPoint { x: p.x, y: height.unwrap_or(0.0) - p.y }
}

fn pixels(m: &xcap::Monitor) -> Option<PxRect> {
    let k = m.scale_factor().ok()?;
    let px = |v: f32| (v * k).round() as i32;
    Some(PxRect { x: px(m.x().ok()? as f32), y: px(m.y().ok()? as f32), w: px(m.width().ok()? as f32), h: px(m.height().ok()? as f32) })
}

pub fn monitor_at_cursor() -> Monitor {
    let p = pointer();
    let all = xcap::Monitor::all().unwrap_or_default();
    let under = |m: &&xcap::Monitor| {
        let r = (|| Some((m.x().ok()? as f64, m.y().ok()? as f64, m.width().ok()? as f64, m.height().ok()? as f64)))();
        r.is_some_and(|(x, y, w, h)| p.x >= x && p.y >= y && p.x < x + w && p.y < y + h)
    };
    let Some(m) = all.iter().find(under).or(all.first()) else { return Monitor::default() };
    let full = pixels(m).unwrap_or_default();
    // Clear of the Dock.
    let dock = (90.0 * m.scale_factor().unwrap_or(1.0)) as i32;
    Monitor { full, work: PxRect { h: full.h - dock, ..full } }
}

pub fn grab(r: PxRect) -> Result<RgbaImage, String> {
    let help = "Allow SloppCrop under System Settings, Privacy & Security, Screen Recording";
    let all = xcap::Monitor::all().map_err(|_| help.to_owned())?;
    let m = all.iter().find(|m| pixels(m) == Some(r)).ok_or("There is no screen to capture")?;
    let img = m.capture_image().map_err(|_| help.to_owned())?;
    let (w, h) = img.dimensions();
    RgbaImage::from_raw(w, h, img.into_raw()).ok_or_else(|| help.into())
}

/// Other programs' windows on this monitor, front to back, relative to its corner.
pub fn windows_on(mon: &Monitor) -> Vec<WinInfo> {
    let mut all = xcap::Window::all().unwrap_or_default();
    all.sort_by_key(|w| std::cmp::Reverse(w.z().unwrap_or(i32::MIN)));
    let look = |w: &xcap::Window| {
        if w.is_minimized().ok()? || w.pid().ok()? == std::process::id() {
            return None;
        }
        let k = w.current_monitor().ok()?.scale_factor().ok()?;
        let px = |v: f32| (v * k).round() as i32;
        let r = PxRect { x: px(w.x().ok()? as f32), y: px(w.y().ok()? as f32), w: px(w.width().ok()? as f32), h: px(w.height().ok()? as f32) };
        let mut rect = r.intersect(&mon.full);
        rect.x -= mon.full.x;
        rect.y -= mon.full.y;
        let title = w.title().ok().filter(|t| !t.is_empty()).or_else(|| w.app_name().ok())?;
        (rect.w > 30 && rect.h > 30).then_some(WinInfo { rect, title })
    };
    all.iter().filter_map(look).collect()
}

fn own_windows(f: impl Fn(&NSWindow)) {
    if let Some(m) = MainThreadMarker::new() {
        NSApplication::sharedApplication(m).windows().iter().for_each(|w| f(&w));
    }
}

pub fn hide_from_capture(hide: bool) {
    let kind = if hide { NSWindowSharingType::NSWindowSharingNone } else { NSWindowSharingType::NSWindowSharingReadOnly };
    own_windows(|w| w.setSharingType(kind));
}

/// Puts the picker over the whole display, menu bar and Dock included.
pub fn cover(_: &egui::Context, name: &str, _: PxRect, quiet: bool) -> bool {
    let Some(m) = MainThreadMarker::new() else { return true };
    let p = unsafe { NSEvent::mouseLocation() };
    let under = |s: &NSScreen| {
        let f = s.frame();
        p.x >= f.origin.x && p.y >= f.origin.y && p.x < f.origin.x + f.size.width && p.y <= f.origin.y + f.size.height
    };
    let Some(frame) = NSScreen::screens(m).iter().find(|s| under(s)).map(|s| s.frame()) else { return true };
    let done = std::cell::Cell::new(false);
    own_windows(|w| {
        if w.title().to_string() == name {
            if !quiet {
                w.setLevel(1000); // Above the menu bar.
            }
            w.setFrame_display(frame, true);
            done.set(true);
        }
    });
    done.get()
}

pub struct Background {
    ctx: egui::Context,
    tx: Sender<Msg>,
    manager: Option<GlobalHotKeyManager>,
    held: RefCell<Vec<HotKey>>,
    /// Which shortcut each registered number stands for.
    ids: Arc<Mutex<Vec<(u32, usize)>>>,
    tray: Option<TrayIcon>,
}

impl Background {
    pub fn start(ctx: egui::Context, tx: Sender<Msg>, keys: [Option<Hotkey>; 3], demo: bool) -> Self {
        if !demo {
            listen_for_copies(ctx.clone(), tx.clone());
        }
        let ids = Arc::new(Mutex::new(Vec::<(u32, usize)>::new()));
        let (c, t, known) = (ctx.clone(), tx.clone(), ids.clone());
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            let i = known.lock().unwrap().iter().find(|k| k.0 == e.id).map(|k| k.1);
            if let (Some(i), HotKeyState::Pressed) = (i, e.state) {
                let _ = t.send(Msg::Shortcut(MODES[i]));
                c.request_repaint();
            }
        }));
        let b = Self {
            tray: tray(ctx.clone(), tx.clone()),
            ctx,
            tx,
            manager: GlobalHotKeyManager::new().ok(),
            held: RefCell::default(),
            ids,
        };
        b.set_keys(keys);
        b
    }

    pub fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub fn set_keys(&self, keys: [Option<Hotkey>; 3]) {
        let mut ok = [false; 3];
        if let Some(m) = &self.manager {
            let mut held = self.held.borrow_mut();
            for h in held.drain(..) {
                let _ = m.unregister(h);
            }
            let mut ids = vec![];
            for (i, k) in keys.iter().enumerate() {
                let Some(h) = k.and_then(hot_key) else { continue };
                ok[i] = m.register(h).is_ok();
                if ok[i] {
                    ids.push((h.id(), i));
                    held.push(h);
                }
            }
            *self.ids.lock().unwrap() = ids;
        }
        let _ = self.tx.send(Msg::Shortcuts(ok));
        self.ctx.request_repaint();
    }

    pub fn point_out(&self) {}

    pub fn announce(&self, _: &str) {}

    pub fn stop(&self) {
        if let Some(t) = &self.tray {
            let _ = t.set_visible(false);
        }
    }
}

fn tray(ctx: egui::Context, tx: Sender<Msg>) -> Option<TrayIcon> {
    let names = ["Capture area", "Capture window", "Capture full screen", "Open SloppCrop", "Preferences…", "Quit"];
    let items = names.map(|n| MenuItem::new(n, true, None));
    let ids = items.each_ref().map(|i| i.id().clone());
    let menu = Menu::new();
    for (i, item) in items.iter().enumerate() {
        if i == 3 || i == 5 {
            menu.append(&PredefinedMenuItem::separator()).ok()?;
        }
        menu.append(item).ok()?;
    }
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let msg = match ids.iter().position(|i| *i == e.id) {
            Some(i @ 0..=2) => Msg::Shortcut(MODES[i]),
            Some(3) => Msg::Show,
            Some(4) => Msg::Preferences,
            Some(5) => Msg::Quit,
            _ => return,
        };
        let _ = tx.send(msg);
        ctx.request_repaint();
    }));
    let icon = Icon::from_rgba(crate::demo::draw_tray_icon(44).into_raw(), 44, 44).ok()?;
    TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(icon).with_tooltip("SloppCrop").build().ok()
}

fn hot_key(k: Hotkey) -> Option<HotKey> {
    let mods = modifiers(k.mods).fold(Modifiers::empty(), |all, m| {
        all | match m {
            settings::CTRL => Modifiers::CONTROL,
            settings::ALT => Modifiers::ALT,
            settings::SHIFT => Modifiers::SHIFT,
            _ => Modifiers::SUPER,
        }
    });
    let name = match k.key {
        0x41..=0x5A => format!("Key{}", char::from(k.key as u8)),
        0x30..=0x39 => format!("Digit{}", char::from(k.key as u8)),
        0x60..=0x69 => format!("Numpad{}", k.key - 0x60),
        0x70..=0x87 => format!("F{}", k.key - 0x6F),
        _ => {
            let known = [
                (0x20, "Space"),
                (0x21, "PageUp"),
                (0x22, "PageDown"),
                (0x23, "End"),
                (0x24, "Home"),
                (0x25, "ArrowLeft"),
                (0x26, "ArrowUp"),
                (0x27, "ArrowRight"),
                (0x28, "ArrowDown"),
                (0x2D, "Insert"),
                (0x2E, "Delete"),
                (0xBA, "Semicolon"),
                (0xBB, "Equal"),
                (0xBC, "Comma"),
                (0xBD, "Minus"),
                (0xBE, "Period"),
                (0xBF, "Slash"),
                (0xC0, "Backquote"),
                (0xDB, "BracketLeft"),
                (0xDC, "Backslash"),
                (0xDD, "BracketRight"),
                (0xDE, "Quote"),
            ];
            known.iter().find(|n| n.0 == k.key)?.1.into()
        }
    };
    Some(HotKey::new(Some(mods), name.parse::<Code>().ok()?))
}

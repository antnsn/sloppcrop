//! What the person has chosen, kept in a small text file between runs.

use crate::editor::{SIZES, Style};
use crate::theme::{self, SWATCHES};
use crate::win::Mode;
use std::path::{Path, PathBuf};

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

pub const MODES: [Mode; 3] = [Mode::Area, Mode::Window, Mode::Full];

/// A key combination: modifiers as Windows counts them, and a Windows key number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hotkey {
    pub mods: u32,
    pub key: u32,
}

impl Hotkey {
    pub fn text(&self) -> String {
        let mut s = String::new();
        let (alt, win) = if cfg!(target_os = "macos") { ("Option+", "Cmd+") } else { ("Alt+", if cfg!(windows) { "Win+" } else { "Super+" }) };
        for (m, name) in [(CTRL, "Ctrl+"), (ALT, alt), (SHIFT, "Shift+"), (WIN, win)] {
            if self.mods & m != 0 {
                s += name;
            }
        }
        s + &key_name(self.key)
    }

    /// Keys that type or move something need a modifier, or they would stop working everywhere else.
    pub fn is_safe(&self) -> bool {
        self.mods & (ALT | CTRL | WIN) != 0 || matches!(self.key, 0x2C | 0x13 | 0x91 | 0x70..=0x87)
    }
}

/// Every key that can be part of a shortcut.
pub fn keys() -> impl Iterator<Item = u32> {
    [0x13, 0x91, 0xE2]
        .into_iter()
        .chain(0x20..=0x28)
        .chain(0x2C..=0x2E)
        .chain(0x30..=0x39)
        .chain(0x41..=0x5A)
        .chain(0x60..=0x87)
        .chain(0xBA..=0xC0)
        .chain(0xDB..=0xDF)
}

fn key_name(key: u32) -> String {
    let fixed = match key {
        0x13 => "Pause",
        0x91 => "Scroll Lock",
        0x20 => "Space",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "Print Screen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x6A => "Num *",
        0x6B => "Num +",
        0x6C => "Num ,",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        _ => "",
    };
    match key {
        _ if !fixed.is_empty() => fixed.into(),
        0x30..=0x39 | 0x41..=0x5A => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Num {}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        // The rest depends on the keyboard's language.
        _ => crate::win::key_letter(key).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| format!("Key {key}")),
    }
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    Nothing,
    Cancel,
    /// A key that needs Ctrl, Alt or the Windows key with it.
    Unsafe,
    Keys(Hotkey),
}

/// Reads a new shortcut from the keys held down right now.
pub fn listen(down: impl Fn(u32) -> bool) -> Heard {
    if down(0x1B) {
        return Heard::Cancel;
    }
    let held = [(ALT, 0x12), (CTRL, 0x11), (SHIFT, 0x10), (WIN, 0x5B), (WIN, 0x5C)];
    let mods = held.iter().filter(|m| down(m.1)).fold(0, |all, m| all | m.0);
    match keys().find(|k| down(*k)) {
        None => Heard::Nothing,
        Some(key) => {
            let h = Hotkey { mods, key };
            if h.is_safe() { Heard::Keys(h) } else { Heard::Unsafe }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// For area, window and full screen, as in `MODES`.
    pub keys: [Option<Hotkey>; 3],
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    /// After a shortcut capture: open the editor instead of the small preview.
    pub open_editor: bool,
    pub copy_at_once: bool,
    pub ask_where: bool,
    pub folder: PathBuf,
    pub jpeg: bool,
    /// Look for new versions once a day.
    pub look_for_updates: bool,
    /// The person has been told once where the app went when it hid in the tray.
    pub told_about_tray: bool,
    /// The last used colours, sizes and so on.
    pub style: Style,
}

pub fn default_keys() -> [Option<Hotkey>; 3] {
    [0x34, 0x35, 0x33].map(|key| Some(Hotkey { mods: ALT | SHIFT, key }))
}

impl Default for Settings {
    fn default() -> Self {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
        Self {
            keys: default_keys(),
            minimize_to_tray: true,
            // Closed, it would take the shortcuts with it. Not on a Mac, where nothing tells yet where the app went.
            close_to_tray: !cfg!(target_os = "macos"),
            open_editor: false,
            copy_at_once: true,
            ask_where: true,
            folder: home.join("Pictures"),
            jpeg: false,
            look_for_updates: true,
            told_about_tray: false,
            style: Style::default(),
        }
    }
}

impl Settings {
    pub fn file() -> Option<PathBuf> {
        let home = || std::env::var_os("HOME").map(PathBuf::from);
        let dir = if cfg!(windows) {
            PathBuf::from(std::env::var_os("APPDATA")?)
        } else if cfg!(target_os = "macos") {
            home()?.join("Library/Application Support")
        } else {
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(home()?.join(".config")))?
        };
        let file = dir.join("SloppCrop").join("settings.txt");
        // The app was called Quick Capture before; bring the person's choices along.
        let old = dir.join("Quick Capture").join("settings.txt");
        if !file.exists() && old.exists() {
            let _ = std::fs::create_dir_all(file.parent()?);
            let _ = std::fs::copy(old, &file);
        }
        Some(file)
    }

    /// Anything missing or unreadable keeps its default.
    pub fn load(file: &Path) -> Self {
        let mut s = Self::default();
        for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            let flag = |old: bool| match value {
                "yes" => true,
                "no" => false,
                _ => old,
            };
            let swatch = |old| SWATCHES.iter().find(|s| s.1 == value).map_or(old, |s| s.0);
            let look = &mut s.style;
            match name {
                "color" => look.color = swatch(look.color),
                "marker" => look.marker = swatch(look.marker),
                "thickness" => look.size = value.parse().ok().filter(|n| *n < SIZES.len()).unwrap_or(look.size),
                "text_size" => look.text_size = value.parse().ok().filter(|n| (8.0..=300.0).contains(n)).unwrap_or(look.text_size),
                "font" => look.face = theme::faces().iter().position(|f| *f == value).unwrap_or(0),
                "highlight_dims" => look.dim = flag(look.dim),
                "hide_with_blur" => look.blur = flag(look.blur),
                "minimize_to_tray" => s.minimize_to_tray = flag(s.minimize_to_tray),
                "close_to_tray" => s.close_to_tray = flag(s.close_to_tray),
                "open_editor" => s.open_editor = flag(s.open_editor),
                // Not the older "copy_at_once": that was saved as "no" for everyone, chosen or not.
                "copy_new" => s.copy_at_once = flag(s.copy_at_once),
                "ask_where" => s.ask_where = flag(s.ask_where),
                "jpeg" => s.jpeg = flag(s.jpeg),
                "look_for_updates" => s.look_for_updates = flag(s.look_for_updates),
                "told_about_tray" => s.told_about_tray = flag(s.told_about_tray),
                "folder" if !value.is_empty() => s.folder = value.into(),
                _ => {
                    let Some(i) = KEY_NAMES.iter().position(|k| *k == name) else { continue };
                    if value == "none" {
                        s.keys[i] = None;
                    } else if let Some(h) = read_key(value) {
                        s.keys[i] = Some(h);
                    }
                }
            }
        }
        s
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        let mut text = String::new();
        for (name, key) in KEY_NAMES.iter().zip(self.keys) {
            let value = key.map_or("none".into(), |h| format!("{} {}", h.mods, h.key));
            text += &format!("{name}={value}\n");
        }
        for (name, on) in [
            ("minimize_to_tray", self.minimize_to_tray),
            ("close_to_tray", self.close_to_tray),
            ("open_editor", self.open_editor),
            ("copy_new", self.copy_at_once),
            ("ask_where", self.ask_where),
            ("jpeg", self.jpeg),
            ("look_for_updates", self.look_for_updates),
            ("told_about_tray", self.told_about_tray),
            ("highlight_dims", self.style.dim),
            ("hide_with_blur", self.style.blur),
        ] {
            text += &format!("{name}={}\n", if on { "yes" } else { "no" });
        }
        let swatch = |c| SWATCHES.iter().find(|s| s.0 == c).map_or("", |s| s.1);
        let look = &self.style;
        text += &format!("color={}\nmarker={}\nthickness={}\ntext_size={}\n", swatch(look.color), swatch(look.marker), look.size, look.text_size);
        // By name, as the list differs between computers.
        text += &format!("font={}\n", theme::faces().get(look.face).unwrap_or(&""));
        text += &format!("folder={}\n", self.folder.display());
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written beside the old file first, so a crash never leaves half of one.
        let new = file.with_extension("new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, file)
    }
}

const KEY_NAMES: [&str; 3] = ["key_area", "key_window", "key_full"];

fn read_key(value: &str) -> Option<Hotkey> {
    let (mods, key) = value.split_once(' ')?;
    let h = Hotkey { mods: mods.parse().ok()?, key: key.parse().ok()? };
    (h.mods < 16 && keys().any(|k| k == h.key) && h.is_safe()).then_some(h)
}

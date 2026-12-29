//! Colours, fonts and the small drawn icons.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, epaint, pos2, vec2,
};
use std::sync::{Arc, OnceLock};

pub const CANVAS: Color32 = Color32::from_rgb(24, 24, 27);
pub const BAR: Color32 = Color32::from_rgb(36, 36, 41);
pub const RAISED: Color32 = Color32::from_rgb(50, 50, 57);
pub const EDGE: Color32 = Color32::from_rgb(60, 60, 68);
pub const TEXT: Color32 = Color32::from_rgb(236, 236, 240);
pub const MUTED: Color32 = Color32::from_rgb(160, 160, 172);
pub const ACCENT: Color32 = Color32::from_rgb(47, 111, 237);

pub const WARN: Color32 = Color32::from_rgb(255, 176, 84);

pub const SWATCHES: [(Color32, &str); 8] = [
    (Color32::from_rgb(240, 62, 62), "Red"),
    (Color32::from_rgb(250, 140, 22), "Orange"),
    (Color32::from_rgb(255, 212, 0), "Yellow"),
    (Color32::from_rgb(46, 184, 92), "Green"),
    (Color32::from_rgb(38, 132, 255), "Blue"),
    (Color32::from_rgb(151, 71, 255), "Purple"),
    (Color32::from_rgb(22, 22, 25), "Black"),
    (Color32::from_rgb(255, 255, 255), "White"),
];

/// Lettering for text on pictures: the name shown, and where it may be found. Only what is there is offered.
const FACES: [(&str, &[&str]); 12] = [
    ("Bold", &["segoeuib.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"]),
    ("Arial", &["arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"]),
    ("Georgia", &["georgia.ttf", "/System/Library/Fonts/Supplemental/Georgia.ttf"]),
    ("Times New Roman", &["times.ttf", "/System/Library/Fonts/Supplemental/Times New Roman.ttf"]),
    ("Comic Sans", &["comic.ttf", "/System/Library/Fonts/Supplemental/Comic Sans MS.ttf"]),
    ("Impact", &["impact.ttf", "/System/Library/Fonts/Supplemental/Impact.ttf"]),
    ("Segoe Print", &["segoepr.ttf"]),
    ("Ink Free", &["Inkfree.ttf"]),
    ("Consolas", &["consola.ttf"]),
    ("Courier New", &["cour.ttf", "/System/Library/Fonts/Supplemental/Courier New.ttf"]),
    ("Serif", &["/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf", "/usr/share/fonts/TTF/DejaVuSerif.ttf", "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf"]),
    ("Typewriter", &["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", "/usr/share/fonts/TTF/DejaVuSansMono.ttf"]),
];

/// The ones this computer has, read once.
fn found() -> &'static [(&'static str, Arc<FontData>)] {
    static FOUND: OnceLock<Vec<(&str, Arc<FontData>)>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let windows = std::env::var("WINDIR").map(|d| format!("{d}\\Fonts\\"));
        let read = |file: &&str| match (file.starts_with('/'), &windows) {
            (true, Err(_)) => std::fs::read(file).ok(),
            (false, Ok(dir)) => std::fs::read(format!("{dir}{file}")).ok(),
            _ => None,
        };
        // Kept for good, so every export can use them without another copy.
        let load = |files: &[&str]| files.iter().find_map(read).map(|b| Arc::new(FontData::from_static(b.leak())));
        FACES.iter().filter_map(|(name, files)| Some((*name, load(files)?))).collect()
    })
}

/// Names of the fonts to choose from; the number of one is what a text mark keeps.
pub fn faces() -> Vec<&'static str> {
    std::iter::once("Standard").chain(found().iter().map(|f| f.0)).collect()
}

pub fn family(face: usize) -> FontFamily {
    match face.checked_sub(1).and_then(|i| found().get(i)) {
        Some((name, _)) => FontFamily::Name((*name).into()),
        None => FontFamily::Proportional,
    }
}

pub fn fonts() -> FontDefinitions {
    static FONT: OnceLock<Option<Arc<FontData>>> = OnceLock::new();
    let mut defs = FontDefinitions::default();
    let font = FONT.get_or_init(|| {
        let dir = std::env::var("WINDIR").ok()?;
        std::fs::read(format!("{dir}\\Fonts\\segoeui.ttf")).ok().map(|b| Arc::new(FontData::from_owned(b)))
    });
    if let Some(font) = font {
        defs.font_data.insert("ui".into(), font.clone());
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }
    // Letters a font lacks come from the standard ones.
    let standard = defs.families[&FontFamily::Proportional].clone();
    for (name, data) in found() {
        defs.font_data.insert((*name).into(), data.clone());
        let all = std::iter::once((*name).to_owned()).chain(standard.iter().cloned()).collect();
        defs.families.insert(FontFamily::Name((*name).into()), all);
    }
    defs
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = CANVAS;
        v.window_fill = BAR;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(7);
        }
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.hovered.weak_bg_fill = EDGE;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        s.spacing.button_padding = vec2(14.0, 7.0);
        s.spacing.item_spacing = vec2(4.0, 4.0);
        s.interaction.selectable_labels = false;
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Area,
    Window,
    Screen,
    Select,
    Crop,
    Arrow,
    Line,
    Rect,
    Fill,
    Ellipse,
    Pen,
    Text,
    Highlight,
    Step,
    Pixelate,
    Undo,
    Redo,
    Trash,
    Close,
    Settings,
}

pub fn icon(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let k = r.width() / 24.0;
    let at = |x: f32, y: f32| pos2(r.min.x + x * k, r.min.y + y * k);
    let bx = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let s = Stroke::new(1.8 * k, c);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), s));
    };
    let boxed = |b: Rect, rad: u8| {
        p.rect_stroke(b, rad, s, StrokeKind::Middle);
    };
    match icon {
        Icon::Area => {
            for (cx, cy, dx, dy) in [(4.0, 5.0, 1.0, 1.0), (20.0, 5.0, -1.0, 1.0), (20.0, 19.0, -1.0, -1.0), (4.0, 19.0, 1.0, -1.0)] {
                line(&[(cx + dx * 4.5, cy), (cx, cy), (cx, cy + dy * 4.5)]);
            }
            line(&[(12.0, 9.0), (12.0, 15.0)]);
            line(&[(9.0, 12.0), (15.0, 12.0)]);
        }
        Icon::Window => {
            boxed(bx(3.5, 5.0, 20.5, 19.0), 2);
            line(&[(3.5, 9.3), (20.5, 9.3)]);
        }
        Icon::Screen => {
            boxed(bx(3.0, 4.5, 21.0, 16.0), 2);
            line(&[(12.0, 16.0), (12.0, 19.8)]);
            line(&[(8.0, 19.8), (16.0, 19.8)]);
        }
        Icon::Select => {
            let pts = [(6.0, 3.5), (6.0, 18.5), (10.0, 15.0), (12.6, 20.5), (15.0, 19.4), (12.5, 14.0), (17.8, 13.8)];
            p.add(Shape::closed_line(pts.iter().map(|q| at(q.0, q.1)).collect(), s));
        }
        Icon::Crop => {
            line(&[(7.0, 2.5), (7.0, 17.0), (21.5, 17.0)]);
            line(&[(2.5, 7.0), (17.0, 7.0), (17.0, 21.5)]);
        }
        Icon::Arrow => {
            line(&[(5.0, 19.0), (18.0, 6.0)]);
            line(&[(9.5, 5.5), (18.5, 5.5), (18.5, 14.5)]);
        }
        Icon::Line => line(&[(5.0, 19.0), (19.0, 5.0)]),
        Icon::Rect => boxed(bx(4.0, 5.5, 20.0, 18.5), 2),
        Icon::Fill => {
            p.rect_filled(bx(3.5, 5.0, 20.5, 19.0), 2, c);
        }
        Icon::Ellipse => {
            p.add(epaint::EllipseShape::stroke(at(12.0, 12.0), vec2(8.5, 7.0) * k, s));
        }
        Icon::Pen => {
            let pts = (0..=20).map(|i| {
                let t = i as f32 / 20.0;
                at(3.5 + 17.0 * t, 12.0 - 5.5 * (t * std::f32::consts::TAU).sin())
            });
            p.add(Shape::line(pts.collect(), s));
        }
        Icon::Text => {
            line(&[(5.0, 7.5), (5.0, 5.0), (19.0, 5.0), (19.0, 7.5)]);
            line(&[(12.0, 5.0), (12.0, 19.5)]);
            line(&[(9.0, 19.5), (15.0, 19.5)]);
        }
        Icon::Highlight => {
            p.rect_filled(bx(3.0, 8.0, 21.0, 16.0), 1, c.gamma_multiply(0.45));
            line(&[(6.0, 12.0), (18.0, 12.0)]);
        }
        Icon::Step => {
            p.circle_stroke(at(12.0, 12.0), 8.8 * k, s);
            line(&[(10.0, 9.8), (12.6, 8.0), (12.6, 16.2)]);
        }
        Icon::Pixelate => {
            for i in 0..4 {
                for j in 0..4 {
                    if (i + j) % 2 == 0 {
                        p.rect_filled(bx(4.0 + 4.0 * i as f32, 4.0 + 4.0 * j as f32, 8.0 + 4.0 * i as f32, 8.0 + 4.0 * j as f32), 0, c);
                    }
                }
            }
        }
        Icon::Undo | Icon::Redo => {
            let m = |x: f32| if icon == Icon::Undo { x } else { 24.0 - x };
            let mut pts = vec![(m(5.0), 9.0), (m(14.0), 9.0)];
            pts.extend((0..=10).map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 10.0;
                (m(14.0 + 4.8 * a.cos()), 13.8 + 4.8 * a.sin())
            }));
            pts.push((m(9.0), 18.6));
            line(&pts);
            line(&[(m(9.0), 4.8), (m(4.8), 9.0), (m(9.0), 13.2)]);
        }
        Icon::Trash => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            line(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
            line(&[(6.5, 7.0), (7.5, 20.0), (16.5, 20.0), (17.5, 7.0)]);
        }
        Icon::Settings => {
            for (y, x) in [(6.0, 15.5), (12.0, 8.5), (18.0, 14.0)] {
                line(&[(4.0, y), (x - 2.4, y)]);
                line(&[(x + 2.4, y), (20.0, y)]);
                p.circle_stroke(at(x, y), 2.4 * k, s);
            }
        }
        Icon::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
    }
}

/// Shortcuts inside the app use Cmd on a Mac.
pub fn keys(text: &str) -> String {
    if cfg!(target_os = "macos") { text.replace("Ctrl", "Cmd") } else { text.to_owned() }
}

pub fn icon_button(ui: &mut Ui, ic: Icon, on: bool, enabled: bool, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), if enabled { Sense::click() } else { Sense::hover() });
    let (bg, fg) = match (on, enabled, resp.hovered()) {
        (true, _, _) => (ACCENT, Color32::WHITE),
        (_, false, _) => (Color32::TRANSPARENT, Color32::from_rgb(92, 92, 102)),
        (_, _, true) => (RAISED, Color32::WHITE),
        _ => (Color32::TRANSPARENT, Color32::from_rgb(206, 206, 214)),
    };
    ui.painter().rect_filled(r, 7, bg);
    icon(ui.painter(), Rect::from_center_size(r.center(), vec2(20.0, 20.0)), ic, fg);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, tip));
    resp.on_hover_text(keys(tip))
}

pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(egui::RichText::new(text).color(Color32::WHITE)).fill(ACCENT))
}

/// A dark label that stays readable on any picture.
pub fn pill(p: &Painter, center: Pos2, text: &str, size: f32) -> Rect {
    let g = p.layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), Color32::WHITE);
    let r = Rect::from_center_size(center, g.size() + vec2(size * 1.5, size * 0.8));
    p.rect_filled(r, CornerRadius::same((r.height() / 2.0).min(14.0) as u8), Color32::from_rgba_unmultiplied(18, 18, 21, 232));
    p.galley(center - g.size() / 2.0, g, Color32::WHITE);
    r
}

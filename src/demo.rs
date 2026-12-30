//! A made-up picture for trying the app without photographing the real screen, and the app icon.

use crate::annot::{Ann, Kind, paint_onto};
use crate::theme::ACCENT;
use eframe::egui::{Color32, FontId, IconData, Pos2, Rect, pos2, vec2};
use image::{Rgba, RgbaImage};

pub fn app_icon() -> IconData {
    IconData { width: 256, height: 256, rgba: draw_icon(256).into_raw() }
}

/// The app icon at the size asked for.
pub fn draw_icon(side: u32) -> RgbaImage {
    sized(include_bytes!("../packaging/icon-256.png"), side)
}

/// The simpler one for the tray and the Mac's menu bar, where there is room for a face and little else.
#[cfg_attr(all(windows, not(test)), allow(dead_code))] // There it comes from tray.ico.
pub fn draw_tray_icon(side: u32) -> RgbaImage {
    sized(include_bytes!("../packaging/tray-256.png"), side)
}

fn sized(png: &[u8], side: u32) -> RgbaImage {
    let icon = image::load_from_memory(png).expect("the icon is built in").to_rgba8();
    image::imageops::resize(&icon, side, side, image::imageops::FilterType::Lanczos3)
}

pub fn picture() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(1600, 1000, Rgba([238, 241, 246, 255]));
    paint_onto(&mut img, |p| {
        let text = |x: f32, y: f32, s: f32, t: &str, c: Color32| {
            let g = p.layout_no_wrap(t.into(), FontId::proportional(s), c);
            p.galley(pos2(x, y), g, c);
        };
        let ink = Color32::from_rgb(40, 44, 58);
        let soft = Color32::from_rgb(120, 126, 142);
        p.rect_filled(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 84.0)), 0, Color32::from_rgb(52, 62, 98));
        text(40.0, 22.0, 30.0, "Garden Club", Color32::WHITE);
        text(48.0, 124.0, 44.0, "Spring planting plan", ink);
        text(48.0, 190.0, 24.0, "Contact: sam@example.com   ·   Phone 555 0142", soft);
        let rows = [("Tomatoes", "12 plants", 0.7), ("Lavender", "8 plants", 0.45), ("Sunflowers", "20 plants", 0.9)];
        for (i, (name, count, part)) in rows.iter().enumerate() {
            let y = 270.0 + i as f32 * 220.0;
            p.rect_filled(Rect::from_min_size(pos2(48.0, y), vec2(1504.0, 190.0)), 14, Color32::WHITE);
            text(84.0, y + 34.0, 32.0, name, ink);
            text(84.0, y + 84.0, 24.0, count, soft);
            p.rect_filled(Rect::from_min_size(pos2(84.0, y + 136.0), vec2(1000.0, 18.0)), 9, Color32::from_rgb(226, 230, 238));
            p.rect_filled(Rect::from_min_size(pos2(84.0, y + 136.0), vec2(1000.0 * part, 18.0)), 9, Color32::from_rgb(72, 176, 120));
            p.rect_filled(Rect::from_min_size(pos2(1330.0, y + 62.0), vec2(180.0, 64.0)), 10, ACCENT);
            text(1386.0, y + 76.0, 26.0, "Open", Color32::WHITE);
        }
    });
    img
}

/// One of each mark.
pub fn marks() -> Vec<Ann> {
    use crate::theme::SWATCHES;
    let mark = |kind, a: (f32, f32), b: (f32, f32), c: usize, size| {
        let mut m = Ann::new(kind, pos2(a.0, a.1), SWATCHES[c].0, size);
        m.b = pos2(b.0, b.1);
        m
    };
    let mut text = mark(Kind::Text, (820.0, 150.0), (820.0, 150.0), 0, 50.0);
    text.text = "Start here".into();
    let mut pen = mark(Kind::Pen, (500.0, 560.0), (500.0, 560.0), 5, 8.0);
    pen.pts = (0..80).map(|i| pos2(480.0 + i as f32 * 5.0, 560.0 + 28.0 * (i as f32 * 0.35).sin())).collect();
    let mut one = mark(Kind::Step, (1290.0, 362.0), (0.0, 0.0), 4, 8.0);
    one.num = 1;
    let mut two = mark(Kind::Step, (1290.0, 582.0), (0.0, 0.0), 4, 8.0);
    two.num = 2;
    vec![
        mark(Kind::Pixelate, (145.0, 188.0), (570.0, 226.0), 0, 5.0),
        mark(Kind::Highlight, (76.0, 306.0), (250.0, 346.0), 2, 5.0),
        mark(Kind::Rect, (1316.0, 318.0), (1524.0, 410.0), 0, 8.0),
        mark(Kind::Arrow, (1080.0, 200.0), (1330.0, 312.0), 0, 12.0),
        mark(Kind::Ellipse, (60.0, 740.0), (300.0, 850.0), 3, 8.0),
        mark(Kind::Line, (90.0, 575.0), (240.0, 575.0), 1, 8.0),
        mark(Kind::Fill, (700.0, 740.0), (960.0, 800.0), 6, 5.0),
        pen,
        text,
        one,
        two,
    ]
}

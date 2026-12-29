//! A made-up picture for trying the app without photographing the real screen, and the app icon.

use crate::annot::{Ann, Kind, paint_onto};
use crate::theme::ACCENT;
use eframe::egui::{Color32, FontId, IconData, Pos2, Rect, Shape, Stroke, pos2, vec2};
use image::{Rgba, RgbaImage};

pub fn app_icon() -> IconData {
    IconData { width: 256, height: 256, rgba: draw_icon(256).into_raw() }
}

/// Capture corners around a mark-up arrow, drawn afresh for each size so small ones stay crisp.
pub fn draw_icon(side: u32) -> RgbaImage {
    let k = side as f32 / 64.0;
    let at = |x: f32, y: f32| pos2(x * k, y * k);
    let mut img = RgbaImage::from_pixel(side, side, Rgba([0, 0, 0, 0]));
    paint_onto(&mut img, |p| {
        p.rect_filled(Rect::from_min_max(at(1.0, 1.0), at(63.0, 63.0)), (15.0 * k) as u8, Color32::WHITE);
    });
    // Light blue at the top to deep blue at the bottom.
    for (_, y, px) in img.enumerate_pixels_mut() {
        let t = y as f32 / side as f32;
        for (c, (top, end)) in [(84.0, 28.0), (156.0, 72.0), (255.0, 214.0)].into_iter().enumerate() {
            px.0[c] = (px.0[c] as f32 / 255.0 * (top + (end - top) * t)) as u8;
        }
    }
    // Few pixels need bolder strokes.
    let w = if side <= 24 { 6.5 } else { 5.0 };
    paint_onto(&mut img, |p| {
        let line = |pts: &[(f32, f32)], w: f32, c: Color32| {
            let pts: Vec<Pos2> = pts.iter().map(|q| at(q.0, q.1)).collect();
            for q in &pts {
                p.circle_filled(*q, w * k / 2.0, c);
            }
            p.add(Shape::line(pts, Stroke::new(w * k, c)));
        };
        for (x, y, dx, dy) in [(13.0, 13.0, 1.0, 1.0), (51.0, 13.0, -1.0, 1.0), (51.0, 51.0, -1.0, -1.0), (13.0, 51.0, 1.0, -1.0)] {
            line(&[(x + dx * 9.0, y), (x, y), (x, y + dy * 9.0)], w, Color32::WHITE);
        }
        let yellow = Color32::from_rgb(255, 214, 51);
        line(&[(24.0, 40.0), (36.0, 28.0)], w + 1.0, yellow);
        p.add(Shape::convex_polygon(vec![at(43.0, 21.0), at(41.0, 37.0), at(27.0, 23.0)], yellow, Stroke::new(1.5 * k, yellow)));
    });
    // Icon files want plain colours beside the see-through edge, not darkened ones.
    for px in img.pixels_mut().filter(|p| p.0[3] > 0) {
        let a = px.0[3] as f32 / 255.0;
        (0..3).for_each(|c| px.0[c] = (px.0[c] as f32 / a).min(255.0) as u8);
    }
    img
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
    let mut text = mark(Kind::Text, (820.0, 150.0), (820.0, 150.0), 0, 8.0);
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

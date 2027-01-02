// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Own glyphs, drawn from lines and polygons (no font symbols, no bitmaps, nothing copied from any vendor tool).
use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, CornerRadius, Align2, FontId};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play, Gear, Chip, Bits, Plug, Plus, Doc, Folder, Wave, Bars, Braces, ChevRight, ChevDown, Close, Search, Info, Warn, Error, Check,
    Top, Arrow, Zero, One, Invert, Clock, Count, ZoomIn, ZoomOut, Fit, Undo, Redo, Sun, Moon, Save, Up, Down, Stop, Stretch, Home, New, Camera, Split, Schem, Live, Pause,
    Rotate, Flip, Block, Maximize, Restore,
    More, Magnet, Sliders, StepPrev, StepNext, ToStart, ToEnd, Keys, Flag, Link, Radix, Tree, AddRow, Compare, ZoomSel,
    Pencil, Gate, Route, Board, Pin, Mem, Cover, Holes, Table,
}

pub fn paint(p: &Painter, c: Pos2, s: f32, icon: Icon, col: Color32) {
    let st = Stroke::new(1.4, col);
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], st);
    let poly = |pts: Vec<Pos2>, fill: Color32| { p.add(Shape::convex_polygon(pts, fill, Stroke::NONE)); };
    let pl = |pts: Vec<Pos2>| { p.add(Shape::line(pts, st)); };
    let o = |dx: f32, dy: f32| pos2(c.x + dx * s, c.y + dy * s);
    match icon {
        Icon::Play => poly(vec![o(-0.55, -0.8), o(0.8, 0.0), o(-0.55, 0.8)], col),
        Icon::Stop => { p.rect_filled(Rect::from_center_size(c, vec2(1.3 * s, 1.3 * s)), CornerRadius::same(2), col); }
        // a dot in a ring: a simulation that keeps running
        Icon::Live => { p.circle_filled(c, 0.38 * s, col); p.circle_stroke(c, 0.85 * s, st); }
        Icon::Pause => { for dx in [-0.4f32, 0.4] { p.rect_filled(Rect::from_center_size(o(dx, 0.0), vec2(0.42 * s, 1.5 * s)), CornerRadius::same(1), col); } }
        Icon::Gear => {
            p.circle_stroke(c, 0.5 * s, st);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = a.sin_cos();
                line(pos2(c.x + cs * 0.72 * s, c.y + sn * 0.72 * s), pos2(c.x + cs * 1.0 * s, c.y + sn * 1.0 * s));
            }
        }
        Icon::Chip => {
            p.rect_stroke(Rect::from_center_size(c, vec2(1.3 * s, 1.3 * s)), CornerRadius::same(2), st, StrokeKind::Inside);
            for k in [-0.4f32, 0.4] {
                line(o(k, -0.65), o(k, -1.0)); line(o(k, 0.65), o(k, 1.0));
                line(o(-0.65, k), o(-1.0, k)); line(o(0.65, k), o(1.0, k));
            }
        }
        Icon::Bits => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * s, 1.5 * s)), CornerRadius::same(2), st, StrokeKind::Inside);
            pl(vec![o(-0.55, -0.3), o(-0.55, 0.3)]);
            p.circle_stroke(o(0.35, 0.0), 0.28 * s, st);
        }
        Icon::Plug => {
            line(o(-0.4, -1.0), o(-0.4, -0.35)); line(o(0.4, -1.0), o(0.4, -0.35));
            p.rect_stroke(Rect::from_min_max(o(-0.8, -0.35), o(0.8, 0.45)), CornerRadius::same(2), st, StrokeKind::Inside);
            line(o(0.0, 0.45), o(0.0, 1.0));
        }
        // one icon per command (review W4): Edit Project, Synthesis, Implementation, Board Simulation, Pin Assignment, Memory, Coverage
        Icon::Pencil => { pl(vec![o(-0.85, 0.85), o(-0.7, 0.3), o(0.45, -0.85), o(0.85, -0.45), o(-0.3, 0.7), o(-0.85, 0.85)]); line(o(0.2, -0.6), o(0.6, -0.2)); }
        Icon::Gate => {
            let mut v = vec![o(-0.5, -0.7)];
            for k in 0..=8 { let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 8.0; v.push(o(0.05 + 0.6 * a.cos(), 0.7 * a.sin())); }
            v.push(o(-0.5, 0.7)); v.push(o(-0.5, -0.7)); pl(v);
            line(o(-1.0, -0.35), o(-0.5, -0.35)); line(o(-1.0, 0.35), o(-0.5, 0.35)); line(o(0.65, 0.0), o(1.0, 0.0));
        }
        Icon::Route => {
            for (x, y) in [(-0.65, -0.6), (0.65, -0.6), (-0.65, 0.6), (0.65, 0.6)] { p.rect_stroke(Rect::from_center_size(o(x, y), vec2(0.6 * s, 0.6 * s)), CornerRadius::same(1), st, StrokeKind::Inside); }
            pl(vec![o(-0.35, -0.6), o(0.0, -0.6), o(0.0, 0.6), o(0.35, 0.6)]);
        }
        Icon::Board => {
            p.rect_stroke(Rect::from_min_max(o(-1.0, -0.75), o(1.0, 0.75)), CornerRadius::same(2), st, StrokeKind::Inside);
            p.rect_filled(Rect::from_center_size(o(0.0, -0.15), vec2(0.65 * s, 0.6 * s)), CornerRadius::same(1), col);
            for k in [-0.6f32, -0.2, 0.2, 0.6] { p.circle_filled(o(k, 0.47), 0.11 * s, col); }
        }
        Icon::Pin => { p.circle_stroke(o(0.0, -0.4), 0.5 * s, st); p.circle_filled(o(0.0, -0.4), 0.17 * s, col); line(o(0.0, 0.1), o(0.0, 0.95)); line(o(-0.4, 0.95), o(0.4, 0.95)); }
        Icon::Mem => {
            p.rect_stroke(Rect::from_min_max(o(-0.9, -0.8), o(0.9, 0.8)), CornerRadius::same(1), st, StrokeKind::Inside);
            line(o(-0.3, -0.8), o(-0.3, 0.8)); for y in [-0.27f32, 0.27] { line(o(-0.9, y), o(0.9, y)); }
        }
        // the holes of a breadboard with one wire
        Icon::Holes => { for x in [-0.75f32, -0.25, 0.25, 0.75] { for y in [-0.6f32, 0.0, 0.6] { p.circle_filled(o(x, y), 0.12 * s, col); } } pl(vec![o(-0.75, -0.6), o(-0.25, 0.0), o(0.75, 0.6)]); }
        Icon::Cover => { for (y, w) in [(-0.6f32, 1.0f32), (0.0, 0.55), (0.6, 0.8)] { line(o(-0.9, y), o(-0.9 + 1.2 * w, y)); } pl(vec![o(0.3, 0.05), o(0.55, 0.35), o(1.0, -0.3)]); }
        // a table with its head line and the line before the result
        Icon::Table => { pl(vec![o(-0.85, -0.75), o(0.85, -0.75), o(0.85, 0.75), o(-0.85, 0.75), o(-0.85, -0.75)]); line(o(-0.85, -0.25), o(0.85, -0.25)); line(o(0.3, -0.75), o(0.3, 0.75)); }
        Icon::Plus => { line(o(-0.8, 0.0), o(0.8, 0.0)); line(o(0.0, -0.8), o(0.0, 0.8)); }
        Icon::Doc => {
            pl(vec![o(-0.6, -0.9), o(0.15, -0.9), o(0.6, -0.45), o(0.6, 0.9), o(-0.6, 0.9), o(-0.6, -0.9)]);
            pl(vec![o(0.15, -0.9), o(0.15, -0.45), o(0.6, -0.45)]);
            line(o(-0.3, 0.05), o(0.3, 0.05)); line(o(-0.3, 0.4), o(0.3, 0.4));
        }
        Icon::Folder => pl(vec![o(-0.9, -0.6), o(-0.3, -0.6), o(-0.05, -0.3), o(0.9, -0.3), o(0.9, 0.7), o(-0.9, 0.7), o(-0.9, -0.6)]),
        Icon::Wave => pl(vec![o(-0.95, 0.5), o(-0.95, -0.5), o(-0.3, -0.5), o(-0.3, 0.5), o(0.35, 0.5), o(0.35, -0.5), o(0.95, -0.5)]),
        Icon::Bars => { for (i, h) in [0.5f32, 1.0, 0.75].iter().enumerate() { let x = -0.65 + i as f32 * 0.65; p.rect_filled(Rect::from_min_max(o(x - 0.2, 0.8 - h * 1.6), o(x + 0.2, 0.8)), CornerRadius::same(1), col); } }
        Icon::Braces => { pl(vec![o(-0.2, -0.9), o(-0.6, -0.5), o(-0.6, 0.5), o(-0.2, 0.9)]); pl(vec![o(0.2, -0.9), o(0.6, -0.5), o(0.6, 0.5), o(0.2, 0.9)]); }
        Icon::Camera => {
            p.rect_stroke(Rect::from_min_max(o(-1.0, -0.55), o(1.0, 0.75)), CornerRadius::same(2), st, StrokeKind::Inside);
            pl(vec![o(-0.45, -0.55), o(-0.3, -0.9), o(0.3, -0.9), o(0.45, -0.55)]);
            p.circle_stroke(o(0.0, 0.1), 0.38 * s, st);
            p.circle_filled(o(0.7, -0.3), 0.09 * s, col);
        }
        // Split view (GS-15): a window frame cut in two panes
        Icon::Split => { p.rect_stroke(Rect::from_min_max(o(-0.95, -0.7), o(0.95, 0.7)), CornerRadius::same(2), st, StrokeKind::Inside); line(o(0.0, -0.7), o(0.0, 0.7)); line(o(-0.6, -0.25), o(-0.3, -0.25)); line(o(0.3, -0.25), o(0.6, -0.25)); }
        // Schematic (GS-6p): two boxes joined by a wire through a third (a block diagram)
        Icon::Schem => { p.rect_stroke(Rect::from_min_max(o(-1.0, -0.8), o(-0.3, -0.2)), CornerRadius::same(1), st, StrokeKind::Inside); p.rect_stroke(Rect::from_min_max(o(-1.0, 0.2), o(-0.3, 0.8)), CornerRadius::same(1), st, StrokeKind::Inside); p.rect_stroke(Rect::from_min_max(o(0.3, -0.3), o(1.0, 0.3)), CornerRadius::same(1), st, StrokeKind::Inside); pl(vec![o(-0.3, -0.5), o(0.0, -0.5), o(0.0, -0.05), o(0.3, -0.05)]); pl(vec![o(-0.3, 0.5), o(0.0, 0.5), o(0.0, 0.05), o(0.3, 0.05)]); }
        Icon::ChevRight => pl(vec![o(-0.3, -0.6), o(0.35, 0.0), o(-0.3, 0.6)]),
        Icon::ChevDown => pl(vec![o(-0.6, -0.3), o(0.0, 0.35), o(0.6, -0.3)]),
        Icon::Close => { line(o(-0.6, -0.6), o(0.6, 0.6)); line(o(-0.6, 0.6), o(0.6, -0.6)); }
        Icon::Search => { p.circle_stroke(o(-0.2, -0.2), 0.55 * s, st); line(o(0.2, 0.2), o(0.85, 0.85)); }
        Icon::Info => { p.circle_filled(c, 0.95 * s, col); p.circle_filled(o(0.0, -0.4), 0.12 * s, Color32::BLACK); p.rect_filled(Rect::from_center_size(o(0.0, 0.25), vec2(0.2 * s, 0.7 * s)), CornerRadius::ZERO, Color32::BLACK); }
        Icon::Warn => { poly(vec![o(0.0, -0.95), o(0.95, 0.75), o(-0.95, 0.75)], col); p.rect_filled(Rect::from_center_size(o(0.0, 0.05), vec2(0.18 * s, 0.7 * s)), CornerRadius::ZERO, Color32::BLACK); p.circle_filled(o(0.0, 0.5), 0.1 * s, Color32::BLACK); }
        Icon::Error => { p.circle_filled(c, 0.95 * s, col); let w = Stroke::new(1.5, Color32::BLACK); p.line_segment([o(-0.4, -0.4), o(0.4, 0.4)], w); p.line_segment([o(-0.4, 0.4), o(0.4, -0.4)], w); }
        Icon::Check => pl(vec![o(-0.7, 0.05), o(-0.2, 0.55), o(0.75, -0.55)]),
        Icon::Top => poly(vec![o(0.0, -0.9), o(0.28, -0.25), o(0.95, -0.2), o(0.45, 0.25), o(0.6, 0.9), o(0.0, 0.55), o(-0.6, 0.9), o(-0.45, 0.25), o(-0.95, -0.2), o(-0.28, -0.25)], col),
        Icon::Arrow => poly(vec![o(-0.55, -0.85), o(0.7, 0.2), o(0.1, 0.28), o(0.4, 0.9), o(0.12, 1.0), o(-0.2, 0.38), o(-0.55, 0.75)], col),
        Icon::Zero => pl(vec![o(-0.9, 0.5), o(0.9, 0.5)]),
        Icon::One => pl(vec![o(-0.9, -0.5), o(0.9, -0.5)]),
        Icon::Invert => { pl(vec![o(-0.9, 0.5), o(-0.1, 0.5), o(-0.1, -0.5), o(0.9, -0.5)]); }
        Icon::Clock => pl(vec![o(-1.0, 0.5), o(-1.0, -0.5), o(-0.5, -0.5), o(-0.5, 0.5), o(0.0, 0.5), o(0.0, -0.5), o(0.5, -0.5), o(0.5, 0.5), o(1.0, 0.5)]),
        Icon::Count => { pl(vec![o(-1.0, 0.6), o(-0.35, 0.6), o(-0.35, 0.0), o(0.3, 0.0), o(0.3, -0.6), o(1.0, -0.6)]); }
        Icon::ZoomIn => { p.circle_stroke(o(-0.15, -0.15), 0.6 * s, st); line(o(0.3, 0.3), o(0.9, 0.9)); line(o(-0.4, -0.15), o(0.1, -0.15)); line(o(-0.15, -0.4), o(-0.15, 0.1)); }
        Icon::ZoomOut => { p.circle_stroke(o(-0.15, -0.15), 0.6 * s, st); line(o(0.3, 0.3), o(0.9, 0.9)); line(o(-0.4, -0.15), o(0.1, -0.15)); }
        Icon::Fit => { line(o(-0.9, 0.0), o(0.9, 0.0)); pl(vec![o(-0.5, -0.4), o(-0.9, 0.0), o(-0.5, 0.4)]); pl(vec![o(0.5, -0.4), o(0.9, 0.0), o(0.5, 0.4)]); line(o(-0.9, -0.7), o(-0.9, 0.7)); line(o(0.9, -0.7), o(0.9, 0.7)); }
        Icon::Undo => { pl(vec![o(-0.3, -0.55), o(-0.8, -0.1), o(-0.3, 0.35)]); pl(vec![o(-0.75, -0.1), o(0.3, -0.1), o(0.8, 0.2), o(0.5, 0.7)]); }
        Icon::Redo => { pl(vec![o(0.3, -0.55), o(0.8, -0.1), o(0.3, 0.35)]); pl(vec![o(0.75, -0.1), o(-0.3, -0.1), o(-0.8, 0.2), o(-0.5, 0.7)]); }
        Icon::Sun => { p.circle_filled(c, 0.42 * s, col); for k in 0..8 { let a = k as f32 * std::f32::consts::FRAC_PI_4; let (sn, cs) = a.sin_cos(); line(pos2(c.x + cs * 0.7 * s, c.y + sn * 0.7 * s), pos2(c.x + cs * 1.0 * s, c.y + sn * 1.0 * s)); } }
        Icon::Moon => {
            // crescent: outer arc through the left side, closed by an inner arc bulging towards the left
            let mut pts = Vec::new();
            for k in 0..=16 { let a = (50.0 + 260.0 * k as f32 / 16.0).to_radians(); pts.push(o(a.cos() * 0.9, -a.sin() * 0.9)); }
            let (e1, e0) = (pts[0], pts[16]);
            for k in 1..16 { let t = k as f32 / 16.0; let mid = o(0.05, 0.0); let u = 1.0 - t; pts.push(pos2(u * u * e0.x + 2.0 * u * t * mid.x + t * t * e1.x, u * u * e0.y + 2.0 * u * t * mid.y + t * t * e1.y)); }
            let first = pts[0]; pts.push(first);
            p.add(Shape::line(pts, Stroke::new(1.5, col)));
        }
        Icon::Save => { p.rect_stroke(Rect::from_center_size(c, vec2(1.7 * s, 1.7 * s)), CornerRadius::same(2), st, StrokeKind::Inside); p.rect_stroke(Rect::from_min_max(o(-0.45, -0.85), o(0.45, -0.25)), CornerRadius::ZERO, st, StrokeKind::Inside); p.rect_stroke(Rect::from_min_max(o(-0.5, 0.2), o(0.5, 0.85)), CornerRadius::ZERO, st, StrokeKind::Inside); }
        Icon::Stretch => { line(o(-0.9, 0.0), o(0.9, 0.0)); pl(vec![o(0.4, -0.45), o(0.9, 0.0), o(0.4, 0.45)]); line(o(-0.9, -0.6), o(-0.9, 0.6)); }
        Icon::Home => { pl(vec![o(-0.9, 0.1), o(0.0, -0.8), o(0.9, 0.1)]); pl(vec![o(-0.6, 0.0), o(-0.6, 0.8), o(0.6, 0.8), o(0.6, 0.0)]); }
        Icon::New => { pl(vec![o(-0.6, -0.9), o(0.15, -0.9), o(0.6, -0.45), o(0.6, 0.9), o(-0.6, 0.9), o(-0.6, -0.9)]); line(o(-0.2, 0.2), o(0.25, 0.2)); line(o(0.02, -0.05), o(0.02, 0.45)); }
        Icon::Up => pl(vec![o(-0.6, 0.3), o(0.0, -0.35), o(0.6, 0.3)]),
        Icon::Down => pl(vec![o(-0.6, -0.3), o(0.0, 0.35), o(0.6, -0.3)]),
        // a quarter turn clockwise: three quarters of a circle from the left, round over the top, ending in an arrowhead pointing down
        Icon::Rotate => {
            let pts: Vec<Pos2> = (0..=18).map(|k| { let a = (180.0 + 270.0 * k as f32 / 18.0).to_radians(); o(0.75 * a.cos(), 0.75 * a.sin()) }).collect();
            let end = *pts.last().unwrap();
            p.add(Shape::line(pts, st));
            poly(vec![pos2(end.x - 0.38 * s, end.y - 0.05 * s), pos2(end.x + 0.05 * s, end.y + 0.45 * s), pos2(end.x + 0.32 * s, end.y - 0.25 * s)], col);
        }
        // mirror left to right: a dashed axis between a filled triangle and its outline
        Icon::Flip => {
            for k in 0..4 { let y = -0.95 + k as f32 * 0.5; line(o(0.0, y), o(0.0, y + 0.3)); }
            poly(vec![o(-0.2, -0.65), o(-0.2, 0.65), o(-0.95, 0.65)], col);
            pl(vec![o(0.2, -0.65), o(0.2, 0.65), o(0.95, 0.65), o(0.2, -0.65)]);
        }
        // a module block: a box with two pins on each side
        Icon::Block => {
            p.rect_stroke(Rect::from_min_max(o(-0.55, -0.85), o(0.55, 0.85)), CornerRadius::same(1), st, StrokeKind::Inside);
            for y in [-0.4f32, 0.4] { line(o(-1.0, y), o(-0.55, y)); line(o(0.55, y), o(1.0, y)); }
        }
        // DEC-135: the controls of the waveform views (own drawings, docs/release/waveform-controls)
        Icon::More => { for dx in [-0.75f32, 0.0, 0.75] { p.circle_filled(o(dx, 0.0), 0.19 * s, col); } }
        Icon::Magnet => {
            p.add(Shape::line(vec![o(-0.65, -0.85), o(-0.65, 0.1), o(-0.45, 0.6), o(0.0, 0.82), o(0.45, 0.6), o(0.65, 0.1), o(0.65, -0.85)], Stroke::new(0.36 * s, col)));
        }
        Icon::Sliders => { for (y, x) in [(-0.6f32, 0.35f32), (0.0, -0.4), (0.6, 0.15)] { line(o(-0.95, y), o(0.95, y)); p.circle_filled(o(x, y), 0.26 * s, col); } }
        Icon::StepPrev => { pl(vec![o(0.55, -0.7), o(-0.35, 0.0), o(0.55, 0.7)]); line(o(-0.7, -0.75), o(-0.7, 0.75)); }
        Icon::StepNext => { pl(vec![o(-0.55, -0.7), o(0.35, 0.0), o(-0.55, 0.7)]); line(o(0.7, -0.75), o(0.7, 0.75)); }
        // the start and the end of a run: two arrow heads at a bar
        Icon::ToStart => { for x in [0.0f32, 0.62] { pl(vec![o(0.3 + x, -0.65), o(-0.3 + x, 0.0), o(0.3 + x, 0.65)]); } line(o(-0.75, -0.75), o(-0.75, 0.75)); }
        Icon::ToEnd => { for x in [0.0f32, 0.62] { pl(vec![o(-0.3 - x, -0.65), o(0.3 - x, 0.0), o(-0.3 - x, 0.65)]); } line(o(0.75, -0.75), o(0.75, 0.75)); }
        // a keyboard: keys and the space bar
        Icon::Keys => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.1 * s, 1.4 * s)), CornerRadius::same(2), st, StrokeKind::Middle);
            for x in [-0.6f32, -0.2, 0.2, 0.6] { p.circle_filled(o(x, -0.28), 0.12 * s, col); }
            line(o(-0.5, 0.3), o(0.5, 0.3));
        }
        Icon::Flag => { line(o(-0.6, -0.9), o(-0.6, 0.95)); poly(vec![o(-0.6, -0.85), o(0.8, -0.4), o(-0.6, 0.1)], col); }
        // two links of a chain, one behind the other
        Icon::Link => { for x in [-0.4f32, 0.4] { p.rect_stroke(Rect::from_center_size(o(x, 0.0), vec2(1.2 * s, 0.8 * s)), CornerRadius::same(3), st, StrokeKind::Middle); } }
        Icon::Radix => { p.text(c, Align2::CENTER_CENTER, "0x", FontId::monospace(1.8 * s), col); }
        Icon::Tree => { line(o(-0.8, -0.75), o(0.9, -0.75)); pl(vec![o(-0.7, -0.75), o(-0.7, 0.7), o(-0.2, 0.7)]); line(o(-0.7, 0.0), o(-0.2, 0.0)); line(o(0.05, 0.0), o(0.9, 0.0)); line(o(0.05, 0.7), o(0.9, 0.7)); }
        Icon::AddRow => { line(o(-0.95, -0.6), o(0.6, -0.6)); line(o(-0.95, 0.0), o(-0.05, 0.0)); line(o(-0.95, 0.6), o(-0.05, 0.6)); line(o(0.55, -0.1), o(0.55, 0.9)); line(o(0.05, 0.4), o(1.05, 0.4)); }
        // two traces that differ in one place
        Icon::Compare => {
            pl(vec![o(-0.95, -0.25), o(-0.35, -0.25), o(-0.35, -0.8), o(0.4, -0.8), o(0.4, -0.25), o(0.95, -0.25)]);
            pl(vec![o(-0.95, 0.8), o(-0.35, 0.8), o(-0.35, 0.25), o(0.0, 0.25), o(0.0, 0.8), o(0.95, 0.8)]);
        }
        Icon::ZoomSel => {
            for x in [-0.85f32, 0.85] { for k in 0..4 { let y = -0.9 + k as f32 * 0.5; line(o(x, y), o(x, y + 0.3)); } }
            line(o(-0.6, 0.0), o(0.6, 0.0)); pl(vec![o(-0.3, -0.3), o(-0.6, 0.0), o(-0.3, 0.3)]); pl(vec![o(0.3, -0.3), o(0.6, 0.0), o(0.3, 0.3)]);
        }
        // U-8a (D12): four corners pointing out (maximize a pane) and pointing in (restore the panes); unlike the window's own square
        Icon::Maximize => { for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] { pl(vec![o(0.9 * x, 0.35 * y), o(0.9 * x, 0.9 * y), o(0.35 * x, 0.9 * y)]); } }
        Icon::Restore => { for (x, y) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] { pl(vec![o(0.3 * x, 0.9 * y), o(0.3 * x, 0.3 * y), o(0.9 * x, 0.3 * y)]); } }
    }
}


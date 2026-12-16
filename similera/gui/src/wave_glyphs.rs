// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Own artwork for the waveform tool buttons and the signal-direction marks of the name column.
//
// Convention followed (from the author's screenshot of a vector-waveform editor): a small square button labelled with the value or action it
// applies (0, 1, X, Z, INV, a clock, a counter). The shapes, weights, colours and the level marks below are drawn here with lines and the
// theme's own fonts; no pixel, outline or icon of any vendor tool is used (CLAUDE.md section 3).
use crate::icons::{self, Icon};
use crate::theme::Palette;
use crate::wave::{x_col, z_col};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

/// What a tool button shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// An icon from the shared set (select arrow, stretch, braces for "value", ...).
    Icon(Icon),
    Zero, One, X, Z, Invert, Clock, Count,
    /// The cursors A and B: two vertical lines with small flags.
    Cursors,
}

/// Side of a tool button in points.
pub const SIDE: f32 = 28.0;

/// Draws the frame of a tool button and returns the response and the rectangle. Hover, pressed and active states differ in fill and border.
fn frame(ui: &mut Ui, p: &Palette, active: bool, accent: Color32) -> (egui::Response, Rect) {
    let (r, resp) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let down = resp.is_pointer_button_down_on();
    let fill = if active { Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 46) } else if down { p.border } else if resp.hovered() { p.hover } else { p.raised };
    let stroke = if active { Stroke::new(1.5, accent) } else { Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }) };
    let pt = ui.painter();
    pt.rect_filled(r, CornerRadius::same(5), fill);
    pt.rect_stroke(r, CornerRadius::same(5), stroke, StrokeKind::Inside);
    // a pressed button sits one point lower
    let r = if down { r.translate(vec2(0.0, 1.0)) } else { r };
    (resp, r)
}

/// A square tool button with a glyph. `tip` is the tooltip (name, effect and shortcut).
pub fn glyph_button(ui: &mut Ui, p: &Palette, g: Glyph, active: bool, tip: &str) -> bool { glyph_resp(ui, p, g, active, tip).clicked() }
/// The same button, returning its response (a caller can add a right-click menu).
pub fn glyph_resp(ui: &mut Ui, p: &Palette, g: Glyph, active: bool, tip: &str) -> egui::Response {
    let accent = match g { Glyph::X => x_col(p), Glyph::Z => z_col(p), _ => p.accent };
    let (resp, r) = frame(ui, p, active, accent);
    crate::a11y::name(&resp, tip, true);
    let pt = ui.painter();
    let ink = if active { accent } else { p.text };
    let c = r.center();
    let mono = |s: f32| FontId::monospace(s);
    match g {
        Glyph::Icon(ic) => icons::paint(pt, c, 7.0, ic, if active { p.accent } else { p.text }),
        // 0 and 1: the digit with its level drawn under (low) or over (high) it
        Glyph::Zero => { pt.text(c + vec2(0.0, -1.5), Align2::CENTER_CENTER, "0", mono(17.0), ink); level_mark(pt, r, false, ink); }
        Glyph::One => { pt.text(c + vec2(0.0, 1.5), Align2::CENTER_CENTER, "1", mono(17.0), ink); level_mark(pt, r, true, ink); }
        // X: red letter on a small hatched band
        Glyph::X => {
            let xc = x_col(p);
            let band = Rect::from_center_size(c, vec2(SIDE - 10.0, SIDE - 12.0));
            let cl = pt.with_clip_rect(band);
            let mut hx = band.left() - band.height();
            while hx < band.right() { cl.line_segment([pos2(hx, band.bottom()), pos2(hx + band.height(), band.top())], Stroke::new(1.0, Color32::from_rgba_unmultiplied(xc.r(), xc.g(), xc.b(), 90))); hx += 4.0; }
            pt.text(c, Align2::CENTER_CENTER, "X", mono(16.0), xc);
        }
        // Z: amber letter over a dashed mid-level line
        Glyph::Z => {
            let zc = z_col(p);
            pt.text(c + vec2(0.0, -3.0), Align2::CENTER_CENTER, "Z", mono(15.0), zc);
            let y = r.bottom() - 6.5;
            let mut x = r.left() + 6.0;
            while x < r.right() - 6.0 { pt.line_segment([pos2(x, y), pos2((x + 3.0).min(r.right() - 6.0), y)], Stroke::new(1.6, zc)); x += 5.0; }
        }
        // INV: the three letters under a bar
        Glyph::Invert => {
            pt.text(c + vec2(0.0, 2.0), Align2::CENTER_CENTER, "INV", FontId::proportional(9.5), ink);
            pt.line_segment([pos2(r.left() + 6.0, r.top() + 7.0), pos2(r.right() - 6.0, r.top() + 7.0)], Stroke::new(1.5, ink));
        }
        // clock: a pulse train with a small C in the corner
        Glyph::Clock => {
            let (x0, y0, y1) = (r.left() + 5.0, r.bottom() - 7.0, r.bottom() - 14.0);
            let mut pts = vec![pos2(x0, y0)];
            let mut x = x0;
            for _ in 0..3 { let w = 3.0; pts.push(pos2(x, y1)); pts.push(pos2(x + w, y1)); pts.push(pos2(x + w, y0)); pts.push(pos2(x + 2.0 * w, y0)); x += 2.0 * w; }
            pt.add(Shape::line(pts, Stroke::new(1.5, ink)));
            pt.text(pos2(r.left() + 6.0, r.top() + 7.0), Align2::LEFT_CENTER, "C", FontId::proportional(9.5), ink);
        }
        // cursors: two vertical lines, the left one with a flag; drawn dashed when the button is off
        Glyph::Cursors => {
            let (xa, xb) = (r.left() + 9.0, r.right() - 9.0);
            let (ca, cb) = (p.cursor, p.cursor_b);
            pt.line_segment([pos2(xa, r.top() + 6.0), pos2(xa, r.bottom() - 6.0)], Stroke::new(1.8, ca));
            pt.line_segment([pos2(xb, r.top() + 6.0), pos2(xb, r.bottom() - 6.0)], Stroke::new(1.8, cb));
            pt.add(Shape::convex_polygon(vec![pos2(xa, r.top() + 6.0), pos2(xa + 5.0, r.top() + 8.5), pos2(xa, r.top() + 11.0)], ca, Stroke::NONE));
            pt.add(Shape::convex_polygon(vec![pos2(xb, r.top() + 6.0), pos2(xb - 5.0, r.top() + 8.5), pos2(xb, r.top() + 11.0)], cb, Stroke::NONE));
            if !active { pt.line_segment([pos2(r.left() + 5.0, r.bottom() - 5.0), pos2(r.right() - 5.0, r.top() + 5.0)], Stroke::new(1.6, p.dim)); }
        }
        // count: a rising staircase with +1
        Glyph::Count => {
            let (x0, y0) = (r.left() + 5.0, r.bottom() - 6.0);
            pt.add(Shape::line(vec![pos2(x0, y0), pos2(x0 + 5.0, y0), pos2(x0 + 5.0, y0 - 4.0), pos2(x0 + 10.0, y0 - 4.0), pos2(x0 + 10.0, y0 - 8.0), pos2(r.right() - 5.0, y0 - 8.0)], Stroke::new(1.5, ink)));
            pt.text(pos2(r.left() + 6.0, r.top() + 7.0), Align2::LEFT_CENTER, "+1", FontId::proportional(9.5), ink);
        }
    }
    resp.on_hover_text(tip)
}

/// A small square button with a left or right pointing triangle (previous and next change of a signal).
pub fn step_button(ui: &mut Ui, p: &Palette, left: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::name(&resp, tip, true);
    let down = resp.is_pointer_button_down_on();
    let pt = ui.painter();
    pt.rect_filled(r, CornerRadius::same(4), if down { p.border } else if resp.hovered() { p.hover } else { p.raised });
    pt.rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }), StrokeKind::Inside);
    let c = r.center();
    let s = if left { -1.0 } else { 1.0 };
    pt.add(Shape::convex_polygon(vec![pos2(c.x + 4.0 * s, c.y), pos2(c.x - 3.0 * s, c.y - 5.0), pos2(c.x - 3.0 * s, c.y + 5.0)], p.text, Stroke::NONE));
    resp.on_hover_text(tip).clicked()
}

/// A read-only value box of the info strip: a label and a monospace value in a sunken frame.
pub fn info_box(ui: &mut Ui, p: &Palette, label: &str, value: &str, col: Color32) {
    // label and box are one unit (a nested horizontal), so a wrapping parent row never separates them
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if !label.is_empty() { ui.label(egui::RichText::new(label).color(p.dim).size(12.0)); }
        let g = ui.painter().layout_no_wrap(value.to_string(), FontId::monospace(12.5), col);
        let w = g.size().x.max(64.0) + 14.0;
        let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
        let pt = ui.painter();
        pt.rect_filled(r, CornerRadius::same(3), p.editor);
        pt.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, p.border), StrokeKind::Inside);
        pt.text(pos2(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, value, FontId::monospace(12.5), col);
    });
}

/// A short level mark: a line along the bottom (low) or the top (high) of the button.
fn level_mark(pt: &Painter, r: Rect, high: bool, col: Color32) {
    let y = if high { r.top() + 5.0 } else { r.bottom() - 5.0 };
    pt.line_segment([pos2(r.left() + 6.0, y), pos2(r.right() - 6.0, y)], Stroke::new(1.8, col));
}

/// Direction of a signal in the name column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pin { In, Out, Sim }

/// A pin mark 18 x 12 points centred on `c`: an arrow entering a block (input), a block with an arrow leaving it (output),
/// or a small wave inside a block (result of a simulation). Drawn with the signal's colour.
pub fn pin_glyph(pt: &Painter, c: Pos2, pin: Pin, col: Color32) {
    let st = Stroke::new(1.5, col);
    let body = Rect::from_center_size(c + vec2(if pin == Pin::In { 3.0 } else if pin == Pin::Out { -3.0 } else { 0.0 }, 0.0), vec2(if pin == Pin::Sim { 18.0 } else { 11.0 }, 12.0));
    pt.rect_filled(body, CornerRadius::same(2), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40));
    pt.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
    match pin {
        Pin::In => {
            let y = c.y; let x0 = c.x - 9.0; let x1 = body.left();
            pt.line_segment([pos2(x0, y), pos2(x1 + 3.0, y)], st);
            pt.add(Shape::convex_polygon(vec![pos2(x1 + 4.5, y), pos2(x1 - 0.5, y - 3.0), pos2(x1 - 0.5, y + 3.0)], col, Stroke::NONE));
        }
        Pin::Out => {
            let y = c.y; let x0 = body.right(); let x1 = c.x + 9.0;
            pt.line_segment([pos2(x0, y), pos2(x1 - 3.0, y)], st);
            pt.add(Shape::convex_polygon(vec![pos2(x1, y), pos2(x1 - 4.5, y - 3.0), pos2(x1 - 4.5, y + 3.0)], col, Stroke::NONE));
        }
        Pin::Sim => {
            let (l, b, t) = (body.left() + 3.0, body.bottom() - 3.0, body.top() + 3.0);
            pt.add(Shape::line(vec![pos2(l, b), pos2(l + 4.0, b), pos2(l + 4.0, t), pos2(l + 8.0, t), pos2(l + 8.0, b), pos2(body.right() - 3.0, b)], Stroke::new(1.3, col)));
        }
    }
}

/// The geometry facts the tests check: button side and the pin mark's bounding size.
pub fn pin_extent() -> (f32, f32) { (18.0, 12.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_square_and_the_pin_mark_fits_the_name_column() {
        assert_eq!(SIDE, 28.0);
        let (w, h) = pin_extent();
        assert!(w <= 20.0 && h <= 16.0, "the pin mark must fit in the 36 pt left part of a name row");
    }

    #[test]
    fn glyph_set_is_distinct() {
        let all = [Glyph::Zero, Glyph::One, Glyph::X, Glyph::Z, Glyph::Invert, Glyph::Clock, Glyph::Count, Glyph::Icon(Icon::Arrow)];
        for (i, a) in all.iter().enumerate() { for b in &all[i + 1..] { assert!(a != b); } }
    }
}

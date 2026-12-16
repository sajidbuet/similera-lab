// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-18 symbols (report 56 section 5): the common textbook distinctive shapes, built here in code from our own dimensions on the 10-unit grid of
// `similera_core::simsch` (pin positions come from its `pin_defs`). Nothing is traced from, measured off or compared with any vendor's symbol library,
// icon set or screenshot; provenance: `docs/research/measurements/v2-schem/symbols-PROVENANCE.md`. Every shape is a list of local points (grid units,
// y down) that is flipped, rotated and placed exactly like the pins, so a symbol and its pins never disagree. Colours come from the caller (theme).
use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Shape, Stroke};
use similera_core::simsch::{Block, Dir, Part, Port, Prim};

/// Grid to screen: `origin` is the screen position of grid point (0, 0), `px` the size of one grid unit in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf { pub origin: Pos2, pub px: f32 }

impl Xf {
    pub fn pt(&self, x: f32, y: f32) -> Pos2 { pos2(self.origin.x + x * self.px, self.origin.y + y * self.px) }
}

/// Local point -> screen, with the same flip and rotation as `simsch::xform`.
fn place(xf: &Xf, at: (i32, i32), rot: u8, flip: bool, x: f32, y: f32) -> Pos2 {
    let (mut a, mut b) = (if flip { -x } else { x }, y);
    for _ in 0..(rot % 4) { let t = a; a = -b; b = t; }
    xf.pt(at.0 as f32 + a, at.1 as f32 + b)
}

pub struct Ink { pub stroke: Color32, pub fill: Color32, pub text: Color32, pub width: f32 }

const SEG: usize = 14;

fn ellipse_front(x0: f32, h: f32, tip: f32) -> Vec<(f32, f32)> {
    // flat back at x = 1, straight top and bottom to x0, then a half ellipse to the tip at mid height
    let (cy, ry, rx) = (h / 2.0, h / 2.0, tip - x0);
    let mut v = vec![(1.0, 0.0), (x0, 0.0)];
    for i in 1..SEG { let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / SEG as f32; v.push((x0 + rx * a.cos(), cy + ry * a.sin())); }
    v.push((x0, h));
    v.push((1.0, h));
    v
}

fn quad(a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    (0..=SEG).map(|i| { let t = i as f32 / SEG as f32; let u = 1.0 - t; (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1) }).collect()
}

/// x of the curved back of an OR-type gate at height y (a shallow arc, 0.7 units deep at mid height).
fn or_back(y: f32, h: f32, shift: f32) -> f32 { let t = y / h; 1.0 + shift + 0.7 * 4.0 * t * (1.0 - t) * 0.5 }

/// The outline (closed) and extra open lines of a primitive, in local coordinates, plus the bubble centre if it has one.
fn shape(p: Prim, inputs: u8) -> (Vec<(f32, f32)>, Vec<Vec<(f32, f32)>>, Option<(f32, f32)>) {
    let n = inputs.clamp(2, 4) as f32;
    let h = 2.0 * n;
    let bubble = matches!(p, Prim::Nand | Prim::Nor | Prim::Xnor | Prim::Not);
    // gates: input stubs from x = 0 to the back, output stub from the tip (or the bubble) to x = 6
    let mut extra: Vec<Vec<(f32, f32)>> = vec![];
    match p {
        Prim::And | Prim::Nand => {
            let t = if bubble { 4.2 } else { 5.0 };
            for i in 0..n as i32 { let y = 2.0 * i as f32 + 1.0; extra.push(vec![(0.0, y), (1.0, y)]); }
            extra.push(vec![(5.0, n), (6.0, n)]);
            (ellipse_front(2.4, h, t), extra, bubble.then_some((4.6, n)))
        }
        Prim::Or | Prim::Nor | Prim::Xor | Prim::Xnor => {
            let t = if bubble { 4.2 } else { 5.0 };
            let shift = if matches!(p, Prim::Xor | Prim::Xnor) { 0.5 } else { 0.0 };
            let mut outline = quad((1.0 + shift, 0.0), (3.6, 0.0), (t, n));
            outline.extend(quad((t, n), (3.6, h), (1.0 + shift, h)).into_iter().skip(1));
            // the back, from bottom to top
            for i in (0..SEG).rev() { let y = h * i as f32 / SEG as f32; if i > 0 { outline.push((or_back(y, h, shift), y)); } }
            // input stubs end at the outer back line (XOR: the extra curve in front of the body)
            for i in 0..n as i32 { let y = 2.0 * i as f32 + 1.0; extra.push(vec![(0.0, y), (if shift > 0.0 { or_back(y, h, 0.0) - 0.1 } else { or_back(y, h, 0.0) }, y)]); }
            if shift > 0.0 { extra.push((0..=SEG).map(|i| { let y = h * i as f32 / SEG as f32; (or_back(y, h, 0.0) - 0.1, y) }).collect()); }
            extra.push(vec![(5.0, n), (6.0, n)]);
            (outline, extra, bubble.then_some((4.6, n)))
        }
        Prim::Not | Prim::Buf => {
            let t = if bubble { 3.2 } else { 3.6 };
            extra.push(vec![(0.0, 1.0), (1.0, 1.0)]);
            extra.push(vec![(if bubble { 4.0 } else { t }, 1.0), (4.0, 1.0)]);
            (vec![(1.0, 0.0), (t, 1.0), (1.0, 2.0)], extra, bubble.then_some((3.6, 1.0)))
        }
        Prim::Tbuf => {
            // a buffer triangle; the enable stub comes up from below and ends on the sloped lower edge (at x = 2 it is 2 - 1/2.6 high)
            extra.push(vec![(0.0, 1.0), (1.0, 1.0)]);
            extra.push(vec![(3.6, 1.0), (4.0, 1.0)]);
            extra.push(vec![(2.0, 2.0 - 1.0 / 2.6), (2.0, 3.0)]);
            (vec![(1.0, 0.0), (3.6, 1.0), (1.0, 2.0)], extra, None)
        }
        Prim::Tff => {
            for y in [1.0, 3.0, 5.0] { extra.push(vec![(0.0, y), (1.0, y)]); }
            extra.push(vec![(5.0, 1.0), (6.0, 1.0)]);
            extra.push(vec![(1.0, 2.4), (1.7, 3.0), (1.0, 3.6)]);
            (vec![(1.0, 0.0), (5.0, 0.0), (5.0, 6.0), (1.0, 6.0)], extra, None)
        }
        Prim::Dff => {
            for y in [1.0, 3.0, 5.0, 7.0] { extra.push(vec![(0.0, y), (1.0, y)]); }
            extra.push(vec![(5.0, 1.0), (6.0, 1.0)]);
            extra.push(vec![(1.0, 4.4), (1.7, 5.0), (1.0, 5.6)]);
            (vec![(1.0, 0.0), (5.0, 0.0), (5.0, 8.0), (1.0, 8.0)], extra, None)
        }
        Prim::Mux2 => {
            for y in [1.0, 3.0] { extra.push(vec![(0.0, y), (1.0, y)]); }
            extra.push(vec![(3.0, 2.0), (4.0, 2.0)]);
            extra.push(vec![(2.0, 4.5), (2.0, 5.0)]);
            (vec![(1.0, 0.0), (3.0, 1.0), (3.0, 4.0), (1.0, 5.0)], extra, None)
        }
        Prim::Mux4 => {
            // a taller trapezoid: four data stubs on the left, the output at mid height, the select stubs end on the sloped bottom edge
            for y in [1.0, 3.0, 5.0, 7.0] { extra.push(vec![(0.0, y), (1.0, y)]); }
            extra.push(vec![(4.0, 4.0), (5.0, 4.0)]);
            extra.push(vec![(3.0, 7.333), (3.0, 9.0)]);
            extra.push(vec![(2.0, 7.667), (2.0, 9.0)]);
            (vec![(1.0, 0.0), (4.0, 1.0), (4.0, 7.0), (1.0, 8.0)], extra, None)
        }
        // drawn by `draw_block` from its pin list
        Prim::Inst => (vec![], vec![], None),
        Prim::Vcc => (vec![], vec![vec![(0.0, 0.0), (0.0, -1.2)], vec![(-0.9, -1.2), (0.9, -1.2)]], None),
        Prim::Gnd => (vec![], vec![vec![(0.0, 0.0), (0.0, 1.0)], vec![(-0.9, 1.0), (0.9, 1.0)], vec![(-0.55, 1.4), (0.55, 1.4)], vec![(-0.2, 1.8), (0.2, 1.8)]], None),
    }
}

/// The outline and pin stubs of a module block (inputs on the left, outputs on the right, as `Block::pin_defs` places them).
fn block_shape(b: &Block) -> (Vec<(f32, f32)>, Vec<Vec<(f32, f32)>>) {
    let (w, h) = b.size();
    let w = w as f32;
    let extra = b.pin_defs().iter().map(|p| { let y = p.dy as f32; if p.out { vec![(w - 1.0, y), (w, y)] } else { vec![(0.0, y), (1.0, y)] } }).collect();
    (vec![(1.0, 0.0), (w - 1.0, 0.0), (w - 1.0, h as f32), (1.0, h as f32)], extra)
}

/// A module block: the box, the pin stubs (a bus pin thicker, with a slash and its width, as a bus is marked on a drawing), the pin names inside, the
/// id above and the module name below.
fn draw_block(pt: &Painter, xf: &Xf, part: &Part, b: &Block, ink: &Ink) {
    let at = (part.x, part.y);
    let pl = |x: f32, y: f32| place(xf, at, part.rot, part.flip, x, y);
    let st = Stroke::new(ink.width, ink.stroke);
    let (outline, _) = block_shape(b);
    let pts: Vec<Pos2> = outline.iter().map(|(x, y)| pl(*x, *y)).collect();
    pt.add(Shape::convex_polygon(pts.clone(), ink.fill, Stroke::NONE));
    pt.add(Shape::closed_line(pts, st));
    let (w, h) = b.size();
    let w = w as f32;
    let small = FontId::proportional((0.9 * xf.px).clamp(6.0, 22.0));
    let tiny = FontId::proportional((0.75 * xf.px).clamp(5.0, 18.0));
    // which way the part's own +x points on screen decides the alignment of the pin names (left-to-right rows, or a column when turned)
    let ex = pl(1.0, 0.0) - pl(0.0, 0.0);
    let across = ex.x.abs() >= ex.y.abs();
    for p in b.pin_defs() {
        let y = p.dy as f32;
        let (x0, x1) = if p.out { (w - 1.0, w) } else { (0.0, 1.0) };
        pt.line_segment([pl(x0, y), pl(x1, y)], if p.width > 1 { Stroke::new(ink.width * 2.2, ink.stroke) } else { st });
        if p.width > 1 {
            let xm = (x0 + x1) * 0.5;
            pt.line_segment([pl(xm - 0.2, y + 0.35), pl(xm + 0.2, y - 0.35)], st);
            pt.text(pl(xm, y - 0.45), Align2::CENTER_BOTTOM, p.width.to_string(), tiny.clone(), ink.text);
        }
        let label = b.pins.iter().find(|q| q.name == p.name).map(|q| q.label()).unwrap_or_default();
        let (lx, toward_plus) = if p.out { (w - 1.3, false) } else { (1.3, true) };
        let al = if !across { Align2::CENTER_CENTER } else if (ex.x > 0.0) == toward_plus { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
        pt.text(pl(if across { lx } else { if p.out { w - 2.0 } else { 2.0 } }, y), al, label, small.clone(), ink.text);
    }
    // the module name under the box, never rotated
    let corners = [(1.0, 0.0), (w - 1.0, 0.0), (1.0, h as f32), (w - 1.0, h as f32)].map(|(x, y)| pl(x, y));
    let bottom = corners.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let cx = corners.iter().map(|p| p.x).sum::<f32>() / 4.0;
    pt.text(pos2(cx, bottom + 0.2 * xf.px), Align2::CENTER_TOP, &b.module, small, ink.text);
}

/// Draws a part: outline, stubs, bubble, the id above, pin names inside the flip-flop and the multiplexer.
pub fn draw_part(pt: &Painter, xf: &Xf, part: &Part, ink: &Ink) {
    let at = (part.x, part.y);
    if part.prim == Prim::Inst {
        if let Some(b) = &part.block { draw_block(pt, xf, part, b, ink); }
        draw_id(pt, xf, part, ink);
        return;
    }
    let (outline, extra, bubble) = shape(part.prim, part.inputs);
    let st = Stroke::new(ink.width, ink.stroke);
    let tr = |v: &[(f32, f32)]| -> Vec<Pos2> { v.iter().map(|(x, y)| place(xf, at, part.rot, part.flip, *x, *y)).collect() };
    if !outline.is_empty() {
        let pts = tr(&outline);
        // the outline may be concave (OR back): fill with a fan from its centre, which is safe for these star-shaped outlines
        let c = pts.iter().fold(vec2(0.0, 0.0), |a, p| a + p.to_vec2()) / pts.len() as f32;
        let c = c.to_pos2();
        for w in 0..pts.len() { let (a, b) = (pts[w], pts[(w + 1) % pts.len()]); pt.add(Shape::convex_polygon(vec![c, a, b], ink.fill, Stroke::NONE)); }
        pt.add(Shape::closed_line(pts, st));
    }
    for l in &extra { pt.add(Shape::line(tr(l), st)); }
    if let Some((bx, by)) = bubble { pt.circle_stroke(place(xf, at, part.rot, part.flip, bx, by), 0.4 * xf.px, st); }
    let small = FontId::proportional((0.9 * xf.px).clamp(6.0, 22.0));
    let lab = |s: &str, x: f32, y: f32, al: Align2| { pt.text(place(xf, at, part.rot, part.flip, x, y), al, s, small.clone(), ink.text); };
    match part.prim {
        Prim::Dff => {
            // centred letters stay inside the body whatever the rotation or flip
            lab("D", 1.7, 1.0, Align2::CENTER_CENTER); lab("EN", 2.1, 3.0, Align2::CENTER_CENTER); lab("R", 1.7, 7.0, Align2::CENTER_CENTER); lab("Q", 4.3, 1.0, Align2::CENTER_CENTER);
            if part.init != 0 { lab("init 1", 3.0, 5.6, Align2::CENTER_CENTER); }
        }
        Prim::Tff => {
            lab("T", 1.7, 1.0, Align2::CENTER_CENTER); lab("R", 1.7, 5.0, Align2::CENTER_CENTER); lab("Q", 4.3, 1.0, Align2::CENTER_CENTER);
            if part.init != 0 { lab("init 1", 3.0, 4.0, Align2::CENTER_CENTER); }
        }
        Prim::Tbuf => lab("en", 2.6, 2.6, Align2::CENTER_CENTER),
        Prim::Mux2 => { lab("0", 1.6, 1.0, Align2::CENTER_CENTER); lab("1", 1.6, 3.0, Align2::CENTER_CENTER); }
        Prim::Mux4 => {
            for (k, y) in [1.0, 3.0, 5.0, 7.0].iter().enumerate() { lab(&k.to_string(), 1.6, *y, Align2::CENTER_CENTER); }
            // which select bit is which: s1 (the high bit) outside its stub on the left, s0 on the right (centred, so any rotation keeps them apart)
            lab("s1", 1.2, 9.4, Align2::CENTER_CENTER); lab("s0", 3.8, 9.4, Align2::CENTER_CENTER);
        }
        Prim::Vcc => lab("1", 0.0, -1.5, Align2::CENTER_BOTTOM),
        _ => {}
    }
    if !matches!(part.prim, Prim::Vcc | Prim::Gnd) { draw_id(pt, xf, part, ink); }
}

/// The id above the body, never rotated.
fn draw_id(pt: &Painter, xf: &Xf, part: &Part, ink: &Ink) {
    let (x0, y0, x1, y1) = part.body();
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| place(xf, (part.x, part.y), part.rot, part.flip, x as f32, y as f32));
    let top = corners.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let cx = corners.iter().map(|p| p.x).sum::<f32>() / 4.0;
    pt.text(pos2(cx, top - 0.2 * xf.px), Align2::CENTER_BOTTOM, &part.id, FontId::proportional((0.9 * xf.px).clamp(6.0, 22.0)), ink.text);
}

/// The flag outline and the pin stub of a port in its own coordinates. Both point in the signal direction (+x before rotation); the input's stub
/// leaves the flag's tip to its pin at x = 3, the output's stub comes from its pin at x = 0 into the flag's back, so the two never look alike.
fn port_shape(dir: Dir) -> ([(f32, f32); 5], [(f32, f32); 2]) {
    match dir {
        Dir::Input => ([(0.0, -0.6), (1.6, -0.6), (2.2, 0.0), (1.6, 0.6), (0.0, 0.6)], [(2.2, 0.0), (3.0, 0.0)]),
        _ => ([(0.8, -0.6), (2.4, -0.6), (3.0, 0.0), (2.4, 0.6), (0.8, 0.6)], [(0.0, 0.0), (0.8, 0.0)]),
    }
}

/// A port: a flag pointing in the signal direction with a short pin line (input: on the right, at the tip; output: on the left, at the back), the
/// name beside it.
pub fn draw_port(pt: &Painter, xf: &Xf, port: &Port, ink: &Ink) {
    let at = (port.x, port.y);
    let (flag, stub) = port_shape(port.dir);
    let pts: Vec<Pos2> = flag.iter().map(|(x, y)| place(xf, at, port.rot, false, *x, *y)).collect();
    let st = Stroke::new(ink.width, ink.stroke);
    pt.add(Shape::convex_polygon(pts.clone(), ink.fill, Stroke::NONE));
    pt.add(Shape::closed_line(pts, st));
    pt.add(Shape::line(stub.iter().map(|(x, y)| place(xf, at, port.rot, false, *x, *y)).collect(), st));
    let font = FontId::proportional((1.0 * xf.px).clamp(7.0, 24.0));
    let name = if port.width > 1 { format!("{}[{}:0]", port.name, port.width - 1) } else { port.name.clone() };
    let (x, al) = if port.dir == Dir::Input { (-0.3, Align2::RIGHT_CENTER) } else { (3.3, Align2::LEFT_CENTER) };
    let p = place(xf, at, port.rot, false, x, 0.0);
    let al = match port.rot % 4 { 0 => al, 2 => if al == Align2::RIGHT_CENTER { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER }, 1 => if port.dir == Dir::Input { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP }, _ => if port.dir == Dir::Input { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM } };
    pt.text(p, al, name, font, ink.text);
}

/// Screen rectangle of a part's body (for hit tests and the selection outline), a little larger than the body.
pub fn part_rect(xf: &Xf, part: &Part) -> eframe::egui::Rect {
    let (x0, y0, x1, y1) = part.body();
    let pts = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| place(xf, (part.x, part.y), part.rot, part.flip, x as f32, y as f32));
    eframe::egui::Rect::from_points(&pts).expand(0.3 * xf.px)
}

pub fn port_rect(xf: &Xf, port: &Port) -> eframe::egui::Rect {
    let pts = [(0.0, -0.6), (3.0, 0.6)].map(|(x, y)| place(xf, (port.x, port.y), port.rot, false, x, y));
    eframe::egui::Rect::from_points(&pts).expand(0.3 * xf.px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use similera_core::simsch::{pin_defs, xform};

    /// Every pin of every primitive lies on a stub end or on the outline, so wires meet the drawing exactly.
    #[test]
    fn every_pin_is_the_end_of_a_drawn_line() {
        for p in Prim::ALL {
            for n in 2..=4u8 {
                let (outline, extra, _) = shape(p, n);
                for pd in pin_defs(p, n) {
                    let hit = extra.iter().chain(std::iter::once(&outline)).any(|l| l.iter().any(|(x, y)| (*x - pd.dx as f32).abs() < 1e-4 && (*y - pd.dy as f32).abs() < 1e-4));
                    assert!(hit, "{} with {n} inputs: pin {} at ({}, {}) has no line end", p.name(), pd.name, pd.dx, pd.dy);
                }
            }
        }
    }

    /// Every pin of a module block is the outer end of its stub, and the stubs never reach into the box.
    #[test]
    fn every_block_pin_is_the_end_of_its_stub() {
        use similera_core::simsch::BlockPin;
        let pin = |n: &str, out, width| BlockPin { name: n.into(), out, width };
        let b = Block { module: "alu".into(), pins: vec![pin("a", false, 8), pin("b", false, 8), pin("op", false, 2), pin("y", true, 8), pin("zero", true, 1)] };
        let (outline, extra) = block_shape(&b);
        for pd in b.pin_defs() {
            assert!(extra.iter().any(|l| l.last().map_or(false, |e| *e == (pd.dx as f32, pd.dy as f32)) || l.first().map_or(false, |e| *e == (pd.dx as f32, pd.dy as f32))), "{}", pd.name);
        }
        let (w, h) = b.size();
        assert_eq!(outline, vec![(1.0, 0.0), (w as f32 - 1.0, 0.0), (w as f32 - 1.0, h as f32), (1.0, h as f32)]);
        assert_eq!(h, 6, "three input rows");
    }

    /// The pin of a port is the end of its stub, and input and output ports are drawn differently.
    #[test]
    fn a_port_pin_is_the_end_of_its_stub_and_the_two_directions_differ() {
        for dir in [Dir::Input, Dir::Output] {
            let p = Port::new("P1", "a", dir, 0, 0);
            let (_, stub) = port_shape(dir);
            assert!(stub.iter().any(|(x, y)| (*x as i32, *y as i32) == p.pin() && x.fract() == 0.0), "{dir:?}");
        }
        assert_ne!(port_shape(Dir::Input), port_shape(Dir::Output));
    }

    #[test]
    fn placement_matches_the_core_transform() {
        let xf = Xf { origin: pos2(0.0, 0.0), px: 1.0 };
        for rot in 0..4u8 { for flip in [false, true] {
            let (x, y) = xform(4, 1, rot, flip);
            assert_eq!(place(&xf, (10, 20), rot, flip, 4.0, 1.0), pos2(10.0 + x as f32, 20.0 + y as f32));
        } }
    }
}

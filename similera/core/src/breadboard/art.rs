// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The picture of the breadboard: where everything lies (`Geo`) and how it looks (a list of simple shapes, `Prim`), used by the window and by the
// SVG file alike. Units: 20 a millimetre, as the board drawings, so the parts and the FPGA board are in proportion. All shapes are drawn here; the
// sizes are those of common parts (hole distance 2.54 mm, DIP body 6.35 mm, 5 mm LED, B3F button 6 x 6 mm, displays from the makers' sheets).
use super::*;
use std::f32::consts::PI;

pub type Rgba = [u8; 4];
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Rect { x: f32, y: f32, w: f32, h: f32, r: f32, fill: Rgba },
    /// an outline inside the rectangle
    Frame { x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba, width: f32 },
    Circle { x: f32, y: f32, r: f32, fill: Rgba },
    Ring { x: f32, y: f32, r: f32, col: Rgba, width: f32 },
    Line { pts: Vec<(f32, f32)>, col: Rgba, width: f32 },
    /// a convex polygon
    Poly { pts: Vec<(f32, f32)>, fill: Rgba },
    /// centred at (x, y)
    Text { x: f32, y: f32, t: String, size: f32, col: Rgba, bold: bool },
}
const fn c(r: u8, g: u8, b: u8) -> Rgba { [r, g, b, 255] }
const fn ca(r: u8, g: u8, b: u8, a: u8) -> Rgba { [r, g, b, a] }
fn shade(k: Rgba, f: f32) -> Rgba { let g = |v: u8| if f < 1.0 { v as f32 * f } else { 255.0 - (255.0 - v as f32) / f }.clamp(0.0, 255.0) as u8; [g(k[0]), g(k[1]), g(k[2]), k[3]] }
const LEG: Rgba = c(168, 172, 178);
const INK: Rgba = c(96, 94, 88);

/// The rows from the top: a rail pair, j to f, the middle gap, e to a, a rail pair. In hole distances from the breadboard's upper edge.
const RAILS: [f32; 4] = [1.4, 2.4, 18.6, 19.6];
const HEIGHT: f32 = 21.0;
fn row_y(r: char) -> f32 { match r { 'f'..='j' => 5.0 + ('j' as u8 - r as u8) as f32, _ => 12.0 + ('e' as u8 - r as u8) as f32 } }
const EDGE: f32 = 1.5;
/// Free space round everything (room for the wires that go round the board).
const MARGIN: f32 = 190.0;
const GAP: f32 = 190.0;
pub const TM_SIZE: (f32, f32) = (1520.0, 1000.0);
const SUPPLY: (f32, f32) = (560.0, 260.0);

/// Where things lie.
#[derive(Clone, Debug, Default)]
pub struct Geo {
    pub size: (f32, f32),
    pub columns: u8,
    /// upper left corner of the breadboard
    pub bb: (f32, f32),
    /// the FPGA board: x, y, w, h
    pub board: Option<(f32, f32, f32, f32)>,
    pub supply: Option<(f32, f32)>,
    pub modules: Vec<(String, f32, f32)>,
    /// the pins that are no holes: (place, x, y, in the board's upper row)
    pub spots: Vec<(Place, f32, f32, bool)>,
    /// the FPGA board's drawing is enlarged by this, and the breadboard is on its right (`BoardPins`)
    pub scale: f32,
    pub beside: bool,
}
impl Geo {
    pub fn new(d: &Doc, b: Option<&BoardPins>) -> Geo {
        let bw = (d.columns as f32 - 1.0 + 2.0 * EDGE) * PITCH;
        let mods: Vec<&Part> = d.parts.iter().filter(|p| p.kind == "tm1638").collect();
        let (tw, th) = b.map_or(SUPPLY, |b| (b.size[0], b.size[1]));
        let row = tw + mods.len() as f32 * (TM_SIZE.0 + GAP);
        let high = if mods.is_empty() { th } else { th.max(TM_SIZE.1) };
        if let Some(b) = b.filter(|b| b.beside) { return Geo::beside(d, b, bw, &mods); }
        let w = bw.max(row);
        let mut g = Geo { scale: 1.0, size: (w + 2.0 * MARGIN, MARGIN + high + GAP + HEIGHT * PITCH + 60.0), columns: d.columns, bb: (MARGIN + (w - bw) / 2.0, MARGIN + high + GAP), ..Default::default() };
        let (x0, y0) = (MARGIN + (w - row) / 2.0, MARGIN + high - th);
        match b {
            Some(b) => { g.board = Some((x0, y0, tw, th)); g.spots.extend(b.pins.iter().map(|p| (Place::Board(p.key.clone()), x0 + p.x, y0 + p.y, p.up))); }
            None => { g.supply = Some((x0, y0)); g.spots.push((Place::Supply(true), x0 + tw - 150.0, y0 + th - 70.0, false)); g.spots.push((Place::Supply(false), x0 + tw - 70.0, y0 + th - 70.0, false)); }
        }
        for (i, p) in mods.iter().enumerate() {
            let (x, y) = (x0 + tw + GAP + i as f32 * (TM_SIZE.0 + GAP), MARGIN + high - TM_SIZE.1);
            g.spots.extend(TM_PINS.iter().enumerate().map(|(k, n)| (Place::Lead(p.id.clone(), n.to_string()), x + 60.0, y + 398.0 + k as f32 * PITCH, false)));
            g.modules.push((p.id.clone(), x, y));
        }
        g
    }
    /// The board on the left, the breadboard on its right with the modules above it.
    fn beside(d: &Doc, b: &BoardPins, bw: f32, mods: &[&Part]) -> Geo {
        let (tw, th) = (b.size[0], b.size[1]);
        let over = if mods.is_empty() { 0.0 } else { TM_SIZE.1 + GAP };
        let high = over + HEIGHT * PITCH;
        let wide = bw.max(mods.len() as f32 * (TM_SIZE.0 + GAP) - GAP);
        let (x, all) = (MARGIN + tw + 1.6 * GAP, th.max(high));
        let (by, y) = (MARGIN + (all - th) / 2.0, MARGIN + (all - high) / 2.0);
        let mut g = Geo { size: (x + wide + MARGIN, all + 2.0 * MARGIN), columns: d.columns, bb: (x, y + over), board: Some((MARGIN, by, tw, th)), scale: b.scale, beside: true, ..Default::default() };
        g.spots.extend(b.pins.iter().map(|p| (Place::Board(p.key.clone()), MARGIN + p.x, by + p.y, p.up)));
        for (i, p) in mods.iter().enumerate() {
            let mx = x + i as f32 * (TM_SIZE.0 + GAP);
            g.spots.extend(TM_PINS.iter().enumerate().map(|(k, n)| (Place::Lead(p.id.clone(), n.to_string()), mx + 60.0, y + 398.0 + k as f32 * PITCH, false)));
            g.modules.push((p.id.clone(), mx, y));
        }
        g
    }
    pub fn col_x(&self, col: u8) -> f32 { self.bb.0 + (EDGE + col as f32 - 1.0) * PITCH }
    pub fn at(&self, p: &Place) -> Option<(f32, f32)> {
        match p {
            Place::Hole(r, col) => (*col <= self.columns).then(|| (self.col_x(*col), self.bb.1 + row_y(*r) * PITCH)),
            Place::Rail(t, plus, col) => (*col <= self.columns).then(|| (self.col_x(*col), self.bb.1 + RAILS[2 * !*t as usize + !*plus as usize] * PITCH)),
            p => self.spots.iter().find(|s| s.0 == *p).map(|s| (s.1, s.2)),
        }
    }
    pub fn text_at(&self, s: &str) -> Option<(f32, f32)> { Place::parse(s).ok().and_then(|p| self.at(&p)) }
    /// The place under a point, at most `reach` away.
    pub fn near(&self, x: f32, y: f32, reach: f32) -> Option<Place> {
        let far = |q: (f32, f32)| (q.0 - x).hypot(q.1 - y);
        let col = ((x - self.bb.0) / PITCH - EDGE + 1.0).round();
        let mut best: Option<(f32, Place)> = None;
        let mut take = |p: Place| { if let Some(q) = self.at(&p) { let f = far(q); if f <= reach && best.as_ref().map_or(true, |b| f < b.0) { best = Some((f, p)); } } };
        if (1.0..=self.columns as f32).contains(&col) {
            let col = col as u8;
            for r in 'a'..='j' { take(Place::Hole(r, col)); }
            if col % 6 != 0 { for (t, p) in [(true, true), (true, false), (false, true), (false, false)] { take(Place::Rail(t, p, col)); } }
        }
        for s in &self.spots { take(s.0.clone()); }
        best.map(|b| b.1)
    }
    /// The box round a part's body and legs: x, y, w, h.
    pub fn part_box(&self, p: &Part) -> Option<(f32, f32, f32, f32)> {
        if p.kind == "tm1638" { return self.modules.iter().find(|m| m.0 == p.id).map(|m| (m.1, m.2, TM_SIZE.0, TM_SIZE.1)); }
        let l: Vec<(f32, f32)> = p.legs(self.columns).ok()?.iter().filter_map(|x| self.at(&x.1)).collect();
        let (x0, x1) = l.iter().fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.0), a.1.max(q.0)));
        let (y0, y1) = l.iter().fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.1), a.1.max(q.1)));
        if l.is_empty() { return None; }
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        Some(match p.kind.as_str() {
            "led" => { let (bx, by) = led_at(l[0], l[1]); let (x0, x1, y0, y1) = (x0.min(bx - 40.0), x1.max(bx + 40.0), y0.min(by - 56.0), y1.max(by)); (x0 - 8.0, y0, x1 - x0 + 16.0, y1 - y0 + 10.0) }
            "resistor" => (x0 - 22.0, y0 - 22.0, x1 - x0 + 44.0, y1 - y0 + 44.0),
            "button" => (cx - 62.0, y0 - 14.0, 124.0, y1 - y0 + 28.0),
            "slide" => (cx - 86.0, cy - 37.0, 172.0, 74.0),
            "digit1" => (cx - 126.0, cy - 190.0, 252.0, 380.0),
            "digit4" => (cx - 503.0, cy - 190.0, 1006.0, 380.0),
            _ => (x0 - 24.0, y0 - 12.0, x1 - x0 + 48.0, y1 - y0 + 24.0),
        })
    }
    /// The body of a part that lies flat on the breadboard and covers the holes under it: x, y, w, h.
    pub fn body(&self, p: &Part) -> Option<(f32, f32, f32, f32)> {
        if matches!(p.kind.as_str(), "led" | "resistor" | "tm1638") { return None; }
        let (x, y, w, h) = self.part_box(p)?;
        Some(match p.kind.as_str() { "slide" | "digit1" | "digit4" => (x, y, w, h), _ => (x, y + h / 2.0 - 60.0, w, 120.0) })
    }
    /// The switch of a part under a point (`Part::switches`).
    pub fn switch_at(&self, p: &Part, x: f32, y: f32) -> Option<usize> {
        let (bx, by, w, h) = self.part_box(p)?;
        if x < bx || x > bx + w || y < by || y > by + h { return None; }
        match p.kind.as_str() {
            "button" | "slide" => Some(0),
            "dip4" | "dip8" => { let l = p.legs(self.columns).ok()?; let x0 = self.at(&l[0].1)?.0; let i = ((x - x0) / PITCH).round(); (i >= 0.0 && (i as usize) < p.switches() && (y - by - h / 2.0).abs() < 48.0).then_some(i as usize) }
            "tm1638" => (0..8).find(|i| { let (kx, ky) = tm_key(*i); (x - bx - kx).abs() < 56.0 && (y - by - ky).abs() < 56.0 }),
            _ => None,
        }
    }
}
fn tm_key(i: usize) -> (f32, f32) { (260.0 + i as f32 * 150.0, 880.0) }
/// The foot of an LED's body: above the middle of its two holes.
fn led_at(a: (f32, f32), b: (f32, f32)) -> (f32, f32) { ((a.0 + b.0) / 2.0, a.1.min(b.1) - 34.0) }

/// The line of a wire: points along a curve that keeps clear of the holes between its ends; wires from the board's upper pins go round the board.
pub fn wire_path(g: &Geo, d: &Doc, i: usize) -> Option<Vec<(f32, f32)>> {
    let w = &d.wires[i];
    let (a, b) = (g.text_at(&w.from)?, g.text_at(&w.to)?);
    if g.beside {
        let pin = |s: &str| matches!(Place::parse(s), Ok(Place::Board(_)));
        match (pin(&w.from), pin(&w.to)) {
            (true, false) => return Some(side_wire(g, d, a, b, &w.to)),
            (false, true) => { let mut v = side_wire(g, d, b, a, &w.from); v.reverse(); return Some(v); }
            _ => {}
        }
    }
    // a pin with free space below it (the board's lower row, the supply) lets the wire go down first
    let low = |s: &str| Place::parse(s).ok().map_or(false, |p| !matches!(p, Place::Lead(..)) && g.spots.iter().any(|x| x.0 == p && !x.3));
    let lead = |s: &str| matches!(Place::parse(s), Ok(Place::Lead(..)));
    // to a module beside the board: over or under the board to its right edge, then across
    if let (Some((bx, by, bw, bh)), true) = (g.board, lead(&w.from) != lead(&w.to)) {
        let (s, a, b, turn) = if lead(&w.to) { (&w.from, a, b, false) } else { (&w.to, b, a, true) };
        if let (Ok(Place::Board(_)), Some(high)) = (Place::parse(s), Place::parse(s).ok().and_then(|p| g.spots.iter().find(|x| x.0 == p)).map(|x| x.3)) {
            let lane = d.wires.iter().filter(|w| lead(&w.from) != lead(&w.to)).flat_map(|w| [&w.from, &w.to]).filter_map(|s| Place::parse(s).ok()).filter_map(|p| g.spots.iter().find(|x| x.0 == p && matches!(p, Place::Board(_)) && x.3 == high && x.1 > a.0)).count() as f32;
            let y = if high { by - 20.0 - 26.0 * lane } else { by + bh + 24.0 + 26.0 * lane };
            let e = (bx + bw + 14.0, y);
            let k = if high { -1.0 } else { 1.0 };
            let mut v = vec![a, (a.0, y - k * 18.0), (a.0 + 6.0, y - k * 5.0), (a.0 + 18.0, y)];
            v.extend(bezier(e, (e.0 + 90.0, e.1), (b.0 - 100.0, b.1), b));
            if turn { v.reverse(); }
            return Some(v);
        }
    }
    // how many wires before this one leave the upper pin row on the same side
    let up = |s: &str| Place::parse(s).ok().and_then(|p| g.spots.iter().find(|x| x.0 == p && x.3).map(|x| x.1));
    let side = |x: f32| g.board.map_or(false, |b| x < b.0 + b.2 / 2.0);
    let one = |x0: f32, from: (f32, f32), to: (f32, f32)| {
        let Some((bx, by, bw, bh)) = g.board else { return curve(from, to, i) };
        let left = side(x0);
        // the pin nearest to the corner takes the inner lane
        let lane = d.wires.iter().flat_map(|w| [&w.from, &w.to]).filter_map(|s| up(s)).filter(|x| side(*x) == left && if left { *x < x0 } else { *x > x0 }).count() as f32;
        let o = 26.0 + 26.0 * lane;
        let (ex, ty) = (if left { bx - o } else { bx + bw + o }, by - o + 6.0);
        let r = 30.0 + 10.0 * lane;
        let s = if left { 1.0 } else { -1.0 };
        let mut v = vec![from, (from.0, ty + 18.0)];
        v.extend([(from.0 - s * 6.0, ty + 5.0), (from.0 - s * 18.0, ty)]);
        for k in 0..=6 { let t = PI / 2.0 * k as f32 / 6.0; v.push((ex + s * r * (1.0 - t.sin()), ty + r * (1.0 - t.cos()))); }
        let low = (ex, by + bh + 10.0);
        v.extend(bezier(low, (ex, low.1 + 90.0), (to.0, to.1 - 120.0), to));
        v
    };
    Some(match (up(&w.from), up(&w.to)) { (Some(x), _) => one(x, a, b), (_, Some(x)) => { let mut v = one(x, b, a); v.reverse(); v }
        _ if low(&w.from) && b.1 > a.1 + 40.0 => drop_line(a, b),
        _ if low(&w.to) && a.1 > b.1 + 40.0 => { let mut v = drop_line(b, a); v.reverse(); v }
        _ => curve(a, b, i) })
}
/// From a Pmod pin `a` of the board on the left to `b`: out of the connector's side, then over or under the breadboard to the hole. The wires of the
/// connectors on the board's left go round below it.
fn side_wire(g: &Geo, d: &Doc, a: (f32, f32), b: (f32, f32), to: &str) -> Vec<(f32, f32)> {
    let Some((bx, by, bw, bh)) = g.board else { return curve(a, b, 0) };
    let lead = matches!(Place::parse(to), Ok(Place::Lead(..)));
    // holes of the upper half are reached from above, the others from below
    let up = b.1 < g.bb.1 + HEIGHT * PITCH / 2.0;
    let end = if lead { (b.0 - 160.0, b.1) } else { (b.0, b.1 + if up { -1.0 } else { 1.0 } * (150.0 + 0.12 * (b.0 - g.bb.0).abs())) };
    if a.0 > bx + bw / 2.0 {
        let k = (0.35 * (b.0 - a.0)).clamp(120.0, 620.0);
        return bezier(a, (a.0 + k, a.1), end, b);
    }
    // a lane of its own: the lowest pin takes the inner one
    let left = |x: f32| x < bx + bw / 2.0;
    let pins: Vec<(f32, f32)> = d.wires.iter().flat_map(|w| [&w.from, &w.to]).filter(|s| matches!(Place::parse(s), Ok(Place::Board(_)))).filter_map(|s| g.text_at(s)).filter(|q| left(q.0)).collect();
    let lane = pins.iter().filter(|q| q.1 > a.1 || q.1 == a.1 && q.0 < a.0).count() as f32;
    let o = 30.0 + (130.0 / pins.len().max(1) as f32).min(24.0) * lane;
    let (lx, ly, r) = (bx - 96.0 - 0.5 * o, by + bh + o, 40.0);
    let mut v = vec![a, (lx + r, a.1)];
    v.extend((1..=6).map(|k| { let t = PI / 2.0 * k as f32 / 6.0; (lx + r * (1.0 - t.sin()), a.1 + r * (1.0 - t.cos())) }));
    v.extend((0..=6).map(|k| { let t = PI / 2.0 * k as f32 / 6.0; (lx + r * (1.0 - t.cos()), ly - r * (1.0 - t.sin())) }));
    let c = (bx + bw, ly);
    v.extend(bezier(c, (c.0 + 260.0, ly), end, b));
    v
}
fn bezier(a: (f32, f32), p: (f32, f32), q: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    (0..=18).map(|k| { let t = k as f32 / 18.0; let u = 1.0 - t; let f = |a: f32, p: f32, q: f32, b: f32| u * u * u * a + 3.0 * u * u * t * p + 3.0 * u * t * t * q + t * t * t * b; (f(a.0, p.0, q.0, b.0), f(a.1, p.1, q.1, b.1)) }).collect()
}
/// From a pin down to a hole: it leaves downwards and comes in from above.
fn drop_line(a: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> { let k = (b.1 - a.1) * 0.45; bezier(a, (a.0, a.1 + k), (b.0, b.1 - k), b) }
fn curve(a: (f32, f32), b: (f32, f32), i: usize) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(1.0);
    if dx.abs() < 3.0 && len < 3.2 * PITCH { return vec![a, b]; }
    // the bow is to the upper or outer side, a little different from wire to wire
    let bow = (0.13 * len).clamp(16.0, 110.0) + (i % 3) as f32 * 9.0;
    let (mut nx, mut ny) = (-dy / len, dx / len);
    if ny > 0.05 || ny.abs() <= 0.05 && nx < 0.0 { nx = -nx; ny = -ny; }
    let p = |t: f32| (a.0 + dx * t + nx * bow, a.1 + dy * t + ny * bow);
    bezier(a, p(0.22), p(0.78), b)
}

/// What moves or shines: by part index and lamp or switch number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    /// switches that are on (pressed): (part, bit)
    pub on: BTreeSet<(usize, usize)>,
    /// brightness 0 to 1 of the lamps that are not dark
    pub lit: BTreeMap<(usize, usize), f32>,
    /// lamps whose level is not known
    pub unknown: BTreeSet<(usize, usize)>,
}

#[derive(Default)]
pub struct Pen { pub out: Vec<Prim> }
impl Pen {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Rgba) { self.out.push(Prim::Rect { x, y, w, h, r, fill }); }
    fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Rgba, width: f32) { self.out.push(Prim::Frame { x, y, w, h, r, col, width }); }
    fn dot(&mut self, x: f32, y: f32, r: f32, fill: Rgba) { self.out.push(Prim::Circle { x, y, r, fill }); }
    fn ring(&mut self, x: f32, y: f32, r: f32, col: Rgba, width: f32) { self.out.push(Prim::Ring { x, y, r, col, width }); }
    fn line(&mut self, pts: Vec<(f32, f32)>, width: f32, col: Rgba) { self.out.push(Prim::Line { pts, col, width }); }
    fn poly(&mut self, pts: Vec<(f32, f32)>, fill: Rgba) { self.out.push(Prim::Poly { pts, fill }); }
    fn text(&mut self, x: f32, y: f32, t: &str, size: f32, col: Rgba, bold: bool) { if !t.is_empty() { self.out.push(Prim::Text { x, y, t: t.into(), size, col, bold }); } }

    /// The breadboard without parts.
    pub fn breadboard(&mut self, g: &Geo) {
        let (x, y) = g.bb;
        let (w, h) = ((g.columns as f32 - 1.0 + 2.0 * EDGE) * PITCH, HEIGHT * PITCH);
        self.rect(x + 7.0, y + 10.0, w, h, 14.0, ca(0, 0, 0, 60));
        self.rect(x, y, w, h, 14.0, c(206, 204, 196));
        self.rect(x + 2.0, y + 2.0, w - 4.0, h - 6.0, 13.0, c(243, 242, 236));
        // the grooves between the rails and the rows, and the middle gap
        for k in [3.7, 17.3] { self.rect(x + 2.0, y + k * PITCH - 3.0, w - 4.0, 6.0, 0.0, c(222, 220, 212)); self.rect(x + 2.0, y + k * PITCH + 3.0, w - 4.0, 2.0, 0.0, c(252, 252, 248)); }
        self.rect(x + 2.0, y + 10.5 * PITCH - 30.0, w - 4.0, 60.0, 0.0, c(220, 218, 210));
        self.rect(x + 2.0, y + 10.5 * PITCH - 30.0, w - 4.0, 7.0, 0.0, c(196, 194, 186));
        self.rect(x + 2.0, y + 10.5 * PITCH + 24.0, w - 4.0, 6.0, 0.0, c(236, 235, 228));
        let (x0, x1) = (g.col_x(1) - 26.0, g.col_x(g.columns) + 26.0);
        for (k, r) in RAILS.iter().enumerate() {
            let plus = k % 2 == 0;
            let (ly, col) = (y + (r + if plus { -0.62 } else { 0.62 }) * PITCH, if plus { c(208, 58, 52) } else { c(52, 92, 186) });
            self.line(vec![(x0, ly), (x1, ly)], 6.0, col);
            for tx in [x0 - 22.0, x1 + 22.0] { self.text(tx, y + r * PITCH, if plus { "+" } else { "\u{2212}" }, 38.0, col, true); }
        }
        for r in 'a'..='j' { for tx in [g.col_x(1) - 46.0, g.col_x(g.columns) + 46.0] { self.text(tx, y + row_y(r) * PITCH, &r.to_string(), 30.0, INK, false); } }
        for n in 1..=g.columns { if n == 1 || n % 5 == 0 { for ty in [4.18, 16.82] { self.text(g.col_x(n), y + ty * PITCH, &n.to_string(), 26.0, INK, false); } } }
        for col in 1..=g.columns {
            for r in 'a'..='j' { let q = (g.col_x(col), y + row_y(r) * PITCH); self.hole(q); }
            if col % 6 != 0 { for r in RAILS { self.hole((g.col_x(col), y + r * PITCH)); } }
        }
    }
    fn hole(&mut self, (x, y): (f32, f32)) { self.rect(x - 13.0, y - 13.0, 26.0, 26.0, 4.0, c(214, 212, 203)); self.rect(x - 9.0, y - 9.0, 18.0, 18.0, 2.0, c(58, 56, 54)); }

    /// The 5 V supply beside a breadboard without an FPGA board.
    pub fn supply(&mut self, g: &Geo) {
        let Some((x, y)) = g.supply else { return };
        let (w, h) = SUPPLY;
        self.rect(x + 6.0, y + 8.0, w, h, 16.0, ca(0, 0, 0, 60));
        self.rect(x, y, w, h, 16.0, c(62, 70, 82));
        self.rect(x + 6.0, y + 6.0, w - 12.0, h - 16.0, 12.0, c(78, 88, 102));
        self.text(x + 190.0, y + 78.0, "Supply", 46.0, c(240, 242, 245), true);
        self.text(x + 190.0, y + 138.0, "5 V DC", 40.0, c(206, 212, 220), false);
        self.dot(x + 60.0, y + 214.0, 9.0, c(90, 220, 110));
        for (s, col, t) in [(&g.spots[0], c(200, 44, 40), "+5V"), (&g.spots[1], c(30, 30, 34), "GND")] { self.dot(s.1, s.2, 27.0, shade(col, 0.7)); self.dot(s.1, s.2, 22.0, col); self.dot(s.1, s.2, 9.0, c(18, 18, 20)); self.text(s.1, s.2 - 50.0, t, 28.0, c(240, 242, 245), true); }
    }
    /// The FPGA board in outline, for the SVG file (the window draws the full picture).
    pub fn board(&mut self, g: &Geo, b: &BoardPins) {
        let Some((x, y, w, h)) = g.board else { return };
        self.rect(x + 7.0, y + 10.0, w, h, 16.0, ca(0, 0, 0, 60));
        self.rect(x, y, w, h, 16.0, c(28, 34, 44));
        self.text(x + w / 2.0, y + h / 2.0, &b.title, 60.0, c(230, 232, 236), true);
        for p in &b.pins {
            let (px, py) = (x + p.x, y + p.y);
            self.dot(px, py, 19.0, c(214, 178, 84)); self.dot(px, py, 9.0, c(30, 28, 24));
            if b.beside { self.text(px + if (super::pmod_pin(&p.key).map_or(0, |k| k.1) > 6) == (p.x > b.size[0] / 2.0) { -42.0 } else { 42.0 }, py, if p.volts == Some(0.0) { "GND" } else if p.volts.is_some() { "3V3" } else { &p.name }, 18.0, c(230, 232, 236), false); }
            else { self.text(px, py + if p.up { 42.0 } else { -42.0 }, &p.name, 22.0, c(230, 232, 236), false); }
        }
    }

    /// The names of the Pmod connectors on their bodies, and their supply pins in the usual colours: red for 3.3 V, black for ground.
    pub fn pmods(&mut self, g: &Geo, b: &BoardPins) {
        let Some((x, y, w, _)) = g.board.filter(|_| b.beside) else { return };
        for p in &b.pins {
            let (px, py) = (x + p.x, y + p.y);
            match p.volts { Some(v) => { self.dot(px, py, 13.0, c(232, 196, 92)); self.dot(px, py, 10.0, if v > 0.0 { c(214, 40, 36) } else { c(16, 16, 18) }); } None => {} }
            // pin 1 is at the connector's side: its body is 22 + 52 drawing units further out
            if let Some((j, 1)) = super::pmod_pin(&p.key) {
                let (out, mid) = (if p.x > w / 2.0 { 74.0 } else { -74.0 } * b.scale, b.pins.iter().filter(|q| super::pmod_pin(&q.key).map(|k| k.0) == Some(j)).map(|q| q.y).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v))));
                self.text(px + out, y + (mid.0 + mid.1) / 2.0, j, 76.0, c(240, 242, 245), true);
            }
        }
    }

    /// A part. `legs`: the ends in the holes; the body is above them.
    pub fn part(&mut self, g: &Geo, d: &Doc, k: usize, v: &Live) {
        let p = &d.parts[k];
        let Ok(l) = p.legs(g.columns) else { return };
        let l: Vec<(f32, f32)> = l.iter().filter_map(|x| g.at(&x.1)).collect();
        if l.is_empty() || l.len() < 2 { return; }
        let on = |i: usize| v.on.contains(&(k, i));
        let lit = |i: usize| v.lit.get(&(k, i)).copied().unwrap_or(0.0);
        let mid = l.iter().fold((0.0, 0.0), |a, q| (a.0 + q.0 / l.len() as f32, a.1 + q.1 / l.len() as f32));
        let label = |s: &mut Pen, x: f32, y: f32, t: &str| if !t.is_empty() { let w = 17.0 * t.chars().count() as f32 + 16.0; s.rect(x - w / 2.0, y - 17.0, w, 34.0, 8.0, ca(255, 255, 255, 215)); s.text(x, y, t, 28.0, c(30, 34, 40), true); };
        match p.kind.as_str() {
            "led" => {
                let (x, y) = led_at(l[0], l[1]);
                let s = if l[0].0 <= l[1].0 { 1.0 } else { -1.0 };
                // the long leg has the bend
                self.line(vec![(x - s * 11.0, y - 6.0), (x - s * 11.0, y + 8.0), (l[0].0, y + 18.0), l[0]], 7.0, shade(LEG, 0.8));
                self.line(vec![(x + s * 11.0, y - 6.0), (x + s * 11.0, y + 12.0), l[1]], 7.0, LEG);
                self.led(x, y, s, &p.color, lit(0), v.unknown.contains(&(k, 0)));
                label(self, x, y - 122.0, p.name());
            }
            "resistor" => {
                let (a, b) = (l[0], l[1]);
                let len = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
                self.line(vec![a, b], 7.0, LEG);
                let body = (len - 40.0).clamp(30.0, 126.0);
                let (cx, cy) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let quad = |f: f32, t: f32, h: f32| [(f, -h), (t, -h), (t, h), (f, h)].map(|(p, q)| (cx + ux * p - uy * q, cy + uy * p + ux * q)).to_vec();
                let hb = body / 2.0;
                let tan = c(222, 198, 152);
                self.poly(quad(-hb + 6.0, hb - 6.0, 17.0), shade(tan, 0.86));
                for e in [-1.0, 1.0] { let (f, t) = (e * hb, e * (hb - 26.0)); self.poly(quad(f.min(t), f.max(t), 21.0), shade(tan, 0.86)); self.poly(quad(f.min(t) + 1.0, f.max(t) - 1.0, 17.0), tan); }
                self.poly(quad(-hb + 26.0, hb - 26.0, 14.0), tan);
                self.poly(quad(-hb + 5.0, hb - 5.0, 4.0), shade(tan, 1.6));
                let bw = body * 0.075;
                for (i, col) in bands(p.ohm).into_iter().enumerate() { let at = body * [-0.36, -0.16, 0.02, 0.36][i]; let h = if i == 0 || i == 3 { 20.0 } else { 17.0 }; self.poly(quad(at - bw / 2.0, at + bw / 2.0, h), col); }
                let (tx, ty) = if ux.abs() > 0.5 { (cx, cy - 44.0) } else { (cx + 74.0, cy) };
                label(self, tx, ty, &short_ohm(p.ohm));
            }
            "button" => {
                for q in &l { self.line(vec![*q, (q.0, mid.1)], 12.0, LEG); }
                let (x, y) = mid;
                self.rect(x - 58.0, y - 54.0, 120.0, 120.0, 8.0, ca(0, 0, 0, 60));
                self.rect(x - 60.0, y - 60.0, 120.0, 120.0, 8.0, c(48, 50, 54));
                self.rect(x - 55.0, y - 55.0, 110.0, 110.0, 6.0, c(196, 199, 204));
                self.rect(x - 55.0, y - 55.0, 110.0, 10.0, 6.0, c(222, 225, 229));
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] { self.dot(x + a * 41.0, y + b * 41.0, 7.0, c(70, 72, 76)); }
                let r = if on(0) { 31.0 } else { 35.0 };
                self.dot(x, y, 39.0, c(120, 123, 128));
                self.dot(x, y, r, if on(0) { c(26, 26, 28) } else { c(42, 43, 46) });
                self.dot(x - 6.0, y - 7.0, r * 0.62, if on(0) { c(34, 34, 37) } else { c(66, 68, 72) });
                label(self, x, y - 100.0, p.name());
            }
            "slide" => {
                let (x, y) = l[1];
                self.rect(x - 84.0, y - 34.0, 172.0, 74.0, 6.0, ca(0, 0, 0, 60));
                self.rect(x - 86.0, y - 37.0, 172.0, 72.0, 6.0, c(150, 154, 160));
                self.rect(x - 82.0, y - 34.0, 164.0, 62.0, 5.0, c(202, 206, 211));
                self.rect(x - 52.0, y - 20.0, 104.0, 36.0, 4.0, c(38, 39, 42));
                let kx = if on(0) { x + 4.0 } else { x - 50.0 };
                self.rect(kx, y - 18.0, 46.0, 32.0, 3.0, c(86, 88, 93));
                for i in 0..4 { self.rect(kx + 7.0 + i as f32 * 9.0, y - 15.0, 4.0, 26.0, 0.0, c(120, 123, 128)); }
                for q in &l { self.rect(q.0 - 5.0, y + 24.0, 10.0, 9.0, 2.0, c(92, 95, 100)); }
                label(self, x, y - 62.0, p.name());
            }
            "dip4" | "dip8" => {
                let n = l.len() / 2;
                for q in &l { self.line(vec![*q, (q.0, mid.1)], 12.0, LEG); }
                let (x0, w) = (l[0].0 - 28.0, (n as f32 - 1.0) * PITCH + 56.0);
                let (y0, h) = (mid.1 - 62.0, 124.0);
                self.rect(x0 + 4.0, y0 + 6.0, w, h, 5.0, ca(0, 0, 0, 60));
                self.rect(x0, y0, w, h, 5.0, c(28, 84, 160));
                self.rect(x0, y0, w, 6.0, 5.0, c(74, 128, 200));
                self.text(x0 + 32.0, y0 + 16.0, "ON", 20.0, c(240, 244, 250), true);
                for i in 0..n {
                    let x = l[i].0;
                    self.rect(x - 13.0, mid.1 - 34.0, 26.0, 66.0, 3.0, c(14, 42, 84));
                    self.rect(x - 11.0, if on(i) { mid.1 - 32.0 } else { mid.1 + 4.0 }, 22.0, 26.0, 2.0, c(240, 240, 238));
                    self.text(x, mid.1 + 47.0, &(i + 1).to_string(), 20.0, c(240, 244, 250), true);
                }
                let names: Vec<&str> = p.label.split_whitespace().collect();
                if names.len() == n { for i in 0..n { self.text(l[i].0, y0 - 38.0, names[i], 24.0, c(30, 34, 40), true); } } else { label(self, mid.0, y0 - 40.0, p.name()); }
            }
            "digit1" | "digit4" => {
                let n = if p.kind == "digit1" { 1 } else { 4 };
                let (w, h) = (if n == 1 { 252.0 } else { 1006.0 }, 380.0);
                let (x0, y0) = (mid.0 - w / 2.0, mid.1 - h / 2.0);
                self.rect(x0 + 6.0, y0 + 9.0, w, h, 5.0, ca(0, 0, 0, 70));
                self.rect(x0, y0, w, h, 5.0, c(222, 224, 222));
                self.rect(x0 + 5.0, y0 + 5.0, w - 10.0, h - 10.0, 3.0, c(38, 38, 42));
                for i in 0..n { self.digit(x0 + 126.0 + i as f32 * 251.0, mid.1, 1.0, &|s| lit(i * 8 + s)); }
                for (i, q) in l.iter().enumerate() { if i == 0 { self.dot(q.0, y0 + h - 14.0, 5.0, c(220, 220, 220)); } }
                label(self, mid.0, y0 - 28.0, p.name());
            }
            "tm1638" => self.module(g, p, &on, &lit),
            kind => {
                let n = l.len() / 2;
                for q in &l { let s = if q.1 > mid.1 { -1.0 } else { 1.0 }; self.rect(q.0 - 11.0, q.1.min(q.1 + s * 24.0), 22.0, 24.0, 2.0, LEG); self.rect(q.0 - 6.0, q.1 - 6.0, 12.0, 12.0, 2.0, shade(LEG, 0.72)); }
                let (x0, w) = (l[0].0 - 24.0, (n as f32 - 1.0) * PITCH + 48.0);
                let (y0, h) = (mid.1 - 63.0, 126.0);
                self.rect(x0 + 4.0, y0 + 7.0, w, h, 5.0, ca(0, 0, 0, 80));
                self.rect(x0, y0, w, h, 5.0, c(34, 35, 38));
                self.rect(x0 + 4.0, y0 + 4.0, w - 8.0, 12.0, 4.0, c(56, 58, 62));
                self.rect(x0 + 4.0, y0 + h - 12.0, w - 8.0, 8.0, 4.0, c(24, 25, 27));
                self.dot(x0 + 2.0, mid.1, 17.0, c(16, 17, 18));
                self.dot(x0 + 26.0, y0 + h - 24.0, 6.0, c(96, 98, 102));
                let fam = p.family();
                self.text(mid.0 + 10.0, mid.1 - 4.0, &format!("{fam}{}", &kind[2..]), 38.0, c(214, 217, 222), true);
                self.text(mid.0 + 10.0, mid.1 + 32.0, p.name(), 24.0, c(150, 196, 240), false);
            }
        }
    }
    fn led(&mut self, x: f32, y: f32, s: f32, colour: &str, lit: f32, unknown: bool) {
        let base = match colour { "green" => c(58, 176, 74), "yellow" => c(228, 190, 40), "blue" => c(64, 116, 226), "white" => c(226, 230, 234), _ => c(214, 48, 44) };
        let k = if lit > 0.0 { base } else { shade(base, 0.72) };
        if lit > 0.0 { let a = |v: f32| (v * lit.clamp(0.25, 1.0)) as u8; for (r, t) in [(128.0, 34.0), (92.0, 60.0), (62.0, 96.0)] { self.dot(x, y - 42.0, r, [base[0], base[1], base[2], a(t)]); } }
        // the flat side of the rim is at the short leg
        self.rect(if s > 0.0 { x - 42.0 } else { x - 34.0 }, y - 14.0, 76.0, 14.0, 4.0, shade(k, 0.72));
        self.dot(x, y - 52.0, 33.0, k);
        self.rect(x - 33.0, y - 52.0, 66.0, 41.0, 0.0, k);
        self.rect(x - 14.0, y - 44.0, 9.0, 32.0, 2.0, shade(k, 0.62));
        self.poly(vec![(x + 3.0, y - 48.0), (x + 18.0, y - 38.0), (x + 12.0, y - 12.0), (x + 3.0, y - 12.0)], shade(k, 0.62));
        if lit > 0.0 { self.dot(x, y - 48.0, 22.0, shade(base, 1.0 + 2.5 * lit.clamp(0.3, 1.0))); self.dot(x, y - 48.0, 11.0, ca(255, 255, 255, (90.0 + 150.0 * lit.min(1.0)) as u8)); }
        self.rect(x - 26.0, y - 62.0, 7.0, 38.0, 3.0, ca(255, 255, 255, 110));
        if unknown { self.text(x, y - 46.0, "?", 40.0, c(255, 255, 255), true); }
    }
    /// One digit about 14.2 mm high, slanted; segments a to g and the point.
    fn digit(&mut self, cx: f32, cy: f32, k: f32, lit: &dyn Fn(usize) -> f32) {
        let (w, h, t) = (68.0 * k, 126.0 * k, 13.0 * k);
        let at = |x: f32, y: f32| (cx - 8.0 * k + x - y * 0.12, cy + y);
        let hor = |y: f32| { let (a, b) = (-w + t * 0.55, w - t * 0.55); vec![at(a, y), at(a + t, y - t), at(b - t, y - t), at(b, y), at(b - t, y + t), at(a + t, y + t)] };
        let ver = |x: f32, a: f32, b: f32| { let (a, b) = (a + t * 0.55, b - t * 0.55); vec![at(x, a), at(x + t, a + t), at(x + t, b - t), at(x, b), at(x - t, b - t), at(x - t, a + t)] };
        let seg = [hor(-h), ver(w, -h, 0.0), ver(w, 0.0, h), hor(h), ver(-w, 0.0, h), ver(-w, -h, 0.0), hor(0.0)];
        let col = |v: f32| if v > 0.02 { let f = v.clamp(0.0, 1.0).sqrt(); [(88.0 + 167.0 * f) as u8, (62.0 - 6.0 * f) as u8, (62.0 - 20.0 * f) as u8, 255] } else { c(74, 72, 76) };
        for (i, s) in seg.into_iter().enumerate() { if lit(i) > 0.02 { let m = s.iter().fold((0.0, 0.0), |a, q| (a.0 + q.0 / 6.0, a.1 + q.1 / 6.0)); self.dot(m.0, m.1, 40.0 * k, ca(255, 50, 40, 26)); } self.poly(s, col(lit(i))); }
        let q = at(w + 32.0 * k, h);
        self.dot(q.0, q.1, 14.0 * k, col(lit(7)));
    }
    fn module(&mut self, g: &Geo, p: &Part, on: &dyn Fn(usize) -> bool, lit: &dyn Fn(usize) -> f32) {
        let Some((_, x, y)) = g.modules.iter().find(|m| m.0 == p.id).cloned() else { return };
        let (w, h) = TM_SIZE;
        self.rect(x + 7.0, y + 10.0, w, h, 14.0, ca(0, 0, 0, 60));
        self.rect(x, y, w, h, 14.0, c(24, 70, 128));
        self.rect(x + 3.0, y + 3.0, w - 6.0, 8.0, 8.0, c(60, 108, 168));
        for (a, b) in [(50.0, 50.0), (w - 50.0, 50.0), (50.0, h - 50.0), (w - 50.0, h - 50.0)] { self.dot(x + a, y + b, 32.0, c(208, 212, 216)); self.dot(x + a, y + b, 22.0, c(238, 238, 234)); }
        for i in 0..8 {
            let (lx, ly) = (x + 260.0 + i as f32 * 150.0, y + 110.0);
            let v = lit(64 + i);
            if v > 0.02 { self.dot(lx, ly, 60.0, ca(255, 60, 50, 60)); }
            self.rect(lx - 26.0, ly - 16.0, 52.0, 32.0, 3.0, c(222, 224, 226));
            self.rect(lx - 17.0, ly - 16.0, 34.0, 32.0, 2.0, if v > 0.02 { c(255, 92, 78) } else { c(150, 60, 58) });
            self.text(lx, ly + 44.0, &format!("LED{}", i + 1), 22.0, c(226, 232, 240), false);
        }
        for b in 0..2 { let bx = x + 180.0 + b as f32 * 660.0; self.rect(bx, y + 250.0, 640.0, 400.0, 6.0, c(222, 224, 222)); self.rect(bx + 5.0, y + 255.0, 630.0, 390.0, 4.0, c(38, 38, 42)); }
        for i in 0..8 { let b = (i / 4) as f32; self.digit(x + 180.0 + b * 660.0 + 92.0 + (i % 4) as f32 * 156.0, y + 450.0, 0.8, &|s| lit(i * 8 + s)); }
        for i in 0..8 {
            let (kx, ky) = tm_key(i);
            let (kx, ky) = (x + kx, y + ky);
            self.rect(kx - 56.0, ky - 56.0, 112.0, 112.0, 6.0, c(48, 50, 54)); self.rect(kx - 52.0, ky - 52.0, 104.0, 104.0, 5.0, c(196, 199, 204));
            self.dot(kx, ky, 38.0, c(120, 123, 128)); self.dot(kx, ky, if on(i) { 30.0 } else { 34.0 }, if on(i) { c(24, 24, 26) } else { c(44, 45, 48) });
            self.text(kx, ky - 78.0, &format!("S{}", i + 1), 24.0, c(226, 232, 240), false);
        }
        for s in g.spots.iter().filter(|s| matches!(&s.0, Place::Lead(id, _) if *id == p.id)) {
            self.rect(s.1 - 22.0, s.2 - 22.0, 44.0, 44.0, 3.0, c(30, 30, 33)); self.dot(s.1, s.2, 11.0, c(214, 178, 84));
            if let Place::Lead(_, n) = &s.0 { self.text(s.1 + 62.0, s.2, n, 24.0, c(240, 244, 250), true); }
        }
        self.text(x + w / 2.0, y + 210.0, p.name(), 30.0, c(226, 232, 240), true);
    }

    /// A wire along `path`. White, yellow and black keep a thin outline, so that they are seen on every ground.
    pub fn wire(&mut self, path: &[(f32, f32)], colour: &str) {
        let k = colour_of(colour);
        let ends = [path[0], path[path.len() - 1]];
        self.line(path.iter().map(|q| (q.0 + 3.0, q.1 + 6.0)).collect(), 24.0, ca(0, 0, 0, 45));
        self.line(path.to_vec(), 25.0, if colour == "black" { c(120, 122, 128) } else { shade(k, 0.58) });
        self.line(path.to_vec(), 19.0, k);
        self.line(path.iter().map(|q| (q.0 - 2.0, q.1 - 3.0)).collect(), 5.0, { let mut h = shade(k, if colour == "black" { 1.35 } else { 1.9 }); h[3] = 170; h });
        for q in ends { self.dot(q.0, q.1, 15.0, shade(k, 0.5)); self.dot(q.0, q.1, 11.0, shade(k, 0.86)); self.dot(q.0 - 3.0, q.1 - 3.0, 4.0, ca(255, 255, 255, 120)); }
    }
    /// The whole drawing, the FPGA board in outline.
    pub fn sheet(d: &Doc, b: Option<&BoardPins>, v: &Live) -> (Geo, Vec<Prim>) {
        let g = Geo::new(d, b);
        let mut s = Pen::default();
        match b { Some(b) => { s.board(&g, b); s.pmods(&g, b); } None => s.supply(&g) }
        s.breadboard(&g);
        for k in order(d) { s.part(&g, d, k, v); }
        for i in 0..d.wires.len() { if let Some(p) = wire_path(&g, d, i) { s.wire(&p, &d.wires[i].color); } }
        (g, s.out)
    }
}
/// The parts from the back to the front: flat ones first, the LEDs that stand up last, from the top row down.
pub fn order(d: &Doc) -> Vec<usize> {
    let mut v: Vec<usize> = (0..d.parts.len()).collect();
    v.sort_by_key(|k| { let p = &d.parts[*k]; let row = p.pins.first().and_then(|s| Place::parse(s).ok()).map_or(0, |q| match q { Place::Hole(r, _) => 200 - r as u8, _ => 0 }); (match p.kind.as_str() { "digit1" | "digit4" => 0, "led" => 2, _ => 1 }, row) });
    v
}
pub fn colour_of(name: &str) -> Rgba { COLOURS.iter().find(|x| x.0 == name).map_or(c(140, 144, 150), |x| c(x.1[0], x.1[1], x.1[2])) }

/// The four colour bands of a resistor: two digits, the power of ten, gold for 5 %.
pub fn bands(ohm: u32) -> [Rgba; 4] {
    const D: [Rgba; 10] = [c(24, 24, 26), c(112, 66, 34), c(204, 40, 36), c(236, 122, 34), c(240, 206, 44), c(44, 146, 66), c(42, 86, 190), c(132, 66, 170), c(140, 142, 146), c(244, 244, 240)];
    let (mut v, mut e) = (ohm.max(1), 0usize);
    while v >= 100 { v = (v + 5) / 10; e += 1; }
    if ohm < 10 { return [D[0], D[v as usize % 10], D[0], c(196, 156, 62)]; }
    [D[(v / 10) as usize % 10], D[(v % 10) as usize], D[e.min(9)], c(196, 156, 62)]
}
fn short_ohm(o: u32) -> String { if o >= 1_000_000 { format!("{}M", o as f32 / 1e6) } else if o >= 1000 { format!("{}k", o as f32 / 1e3) } else { format!("{o}") } }

/// The drawing as an SVG file (a lab sheet, a print).
pub fn svg(size: (f32, f32), v: &[Prim]) -> String {
    let col = |k: &Rgba| format!("rgb({},{},{})", k[0], k[1], k[2]);
    let op = |n: &str, k: &Rgba| if k[3] == 255 { String::new() } else { format!(" {n}-opacity=\"{:.2}\"", k[3] as f32 / 255.0) };
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let pts = |v: &[(f32, f32)]| v.iter().map(|q| format!("{:.1},{:.1}", q.0, q.1)).collect::<Vec<_>>().join(" ");
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.1}mm\" height=\"{:.1}mm\" viewBox=\"0 0 {:.0} {:.0}\" font-family=\"Arial, Helvetica, sans-serif\" text-anchor=\"middle\">\n<!-- Drawn by SIMILERA from {FILE} -->\n<rect width=\"100%\" height=\"100%\" fill=\"white\"/>\n", size.0 / 20.0, size.1 / 20.0, size.0, size.1);
    for p in v {
        o += &match p {
            Prim::Rect { x, y, w, h, r, fill } => format!("<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{r:.1}\" fill=\"{}\"{}/>\n", col(fill), op("fill", fill)),
            Prim::Frame { x, y, w, h, r, col: k, width } => format!("<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{r:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\"{}/>\n", x + width / 2.0, y + width / 2.0, w - width, h - width, col(k), op("stroke", k)),
            Prim::Circle { x, y, r, fill } => format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" fill=\"{}\"{}/>\n", col(fill), op("fill", fill)),
            Prim::Ring { x, y, r, col: k, width } => format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\"{}/>\n", col(k), op("stroke", k)),
            Prim::Line { pts: v, col: k, width } => format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{}/>\n", pts(v), col(k), op("stroke", k)),
            Prim::Poly { pts: v, fill } => format!("<polygon points=\"{}\" fill=\"{}\"{}/>\n", pts(v), col(fill), op("fill", fill)),
            Prim::Text { x, y, t, size, col: k, bold } => format!("<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"{size:.1}\" fill=\"{}\"{}>{}</text>\n", y + size * 0.36, col(k), if *bold { " font-weight=\"bold\"" } else { "" }, esc(t)),
        };
    }
    o + "</svg>\n"
}

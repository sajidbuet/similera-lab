// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Placing and moving on the drawing: where a new part goes for a point under the pointer, what a move gives, and whether a part fits there.
use super::art::Geo;
use super::*;

/// What a selection holds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item { Part(String), Wire(usize) }

fn over_gap(kind: &str) -> bool { matches!(kind, "button" | "dip4" | "dip8") || chips::def(kind).is_some() }
/// The lower row of a display whose middle is nearest to `y`.
fn digit_row(g: &Geo, y: f32) -> char { ['e', 'd', 'c', 'b'][((y - g.bb.1) / PITCH - 9.0).round().clamp(0.0, 3.0) as usize] }
fn col_of(g: &Geo, x: f32) -> i32 { ((x - g.bb.0) / PITCH - 0.5).round() as i32 }

/// A new part of this kind at a point of the drawing, with the usual values: an LED across two holes, a 330 Ohm resistor over three, a chip
/// across the middle gap. `None`: the point is not on the breadboard.
pub fn new_part(d: &Doc, g: &Geo, volts: f32, kind: &str, x: f32, y: f32) -> Option<Part> {
    let mut p = Part { id: d.free_id(kind), kind: kind.into(), ..Default::default() };
    if kind == "tm1638" { return Some(p); }
    let (w, h) = (g.col_x(d.columns) - g.col_x(1), 21.0 * PITCH);
    if x < g.bb.0 || x > g.bb.0 + w + 3.0 * PITCH || y < g.bb.1 || y > g.bb.1 + h { return None; }
    let n = d.columns as i32;
    let start = |legs: i32| (col_of(g, x) - (legs - 1) / 2).clamp(1, (n - legs + 1).max(1));
    match kind {
        "led" | "resistor" => {
            let a = g.near(x, y, 60.0)?;
            let span = if kind == "led" { 1 } else { 4 };
            let to = |k: i32| match &a { Place::Hole(r, c) => Some(Place::Hole(*r, u8::try_from(*c as i32 + k).ok()?)), Place::Rail(t, p, c) => Some(Place::Rail(*t, *p, u8::try_from(*c as i32 + k).ok()?)), _ => None };
            let (from, end) = match to(span).filter(|q| g.at(q).is_some()) { Some(b) => (a.clone(), b), None => (to(-span)?, a.clone()) };
            p.pins = vec![from.text(), end.text()];
            if kind == "led" { p.color = "red".into(); } else { p.ohm = 330; }
        }
        "button" => p.pins = vec![Place::Hole('e', start(3) as u8).text()],
        "slide" => { let Place::Hole(r, _) = g.near(x, y, 60.0)? else { return None }; p.pins = vec![Place::Hole(r, start(3) as u8).text()]; }
        "dip4" | "dip8" => p.pins = vec![Place::Hole('e', start(if kind == "dip4" { 4 } else { 8 }) as u8).text()],
        "digit1" | "digit4" => p.pins = vec![Place::Hole(digit_row(g, y), start(if kind == "digit1" { 5 } else { 6 }) as u8).text()],
        k => {
            let legs = chips::logic(k)?.pins.len() as i32 / 2;
            p.pins = vec![Place::Hole('e', start(legs) as u8).text()];
            if volts < 4.0 { p.family = "74HC".into(); }
        }
    }
    Some(p)
}

/// The document with the items moved by (dx, dy) drawing units, to the nearest holes. `None`: something would leave the breadboard.
pub fn moved(d: &Doc, g: &Geo, items: &BTreeSet<Item>, dx: f32, dy: f32) -> Option<Doc> {
    let mut o = d.clone();
    let shift = |s: &str| -> Option<String> { let q = Place::parse(s).ok()?; if matches!(q, Place::Board(_) | Place::Supply(_) | Place::Lead(..)) { return Some(s.into()); } let (x, y) = g.at(&q)?; Some(g.near(x + dx, y + dy, 0.8 * PITCH).filter(|q| matches!(q, Place::Hole(..) | Place::Rail(..)))?.text()) };
    for i in items {
        match i {
            Item::Part(id) => {
                let p = o.parts.iter_mut().find(|p| p.id == *id)?;
                let wide = matches!(p.kind.as_str(), "digit1" | "digit4");
                if over_gap(&p.kind) || wide {
                    let Place::Hole(r, c) = Place::parse(p.pins.first()?).ok()? else { return None };
                    let c = u8::try_from(c as i32 + (dx / PITCH).round() as i32).ok().filter(|c| *c >= 1)?;
                    let r = if wide { digit_row(g, g.at(&Place::Hole(r, 1))?.1 - 3.0 * PITCH + dy) } else { r };
                    p.pins = vec![Place::Hole(r, c).text()];
                } else { for s in p.pins.iter_mut() { *s = shift(s)?; } }
                p.legs(o.columns).ok()?;
            }
            Item::Wire(k) => { let w = o.wires.get_mut(*k)?; w.from = shift(&w.from)?; w.to = shift(&w.to)?; }
        }
    }
    Some(o)
}

/// Can this part stay where it is: every leg in a hole of its own, nothing under or over it?
pub fn fits(d: &Doc, g: &Geo, id: &str) -> Result<(), String> {
    let p = d.part(id).ok_or("no such part")?;
    let legs: Vec<Place> = p.legs(d.columns)?.into_iter().map(|l| l.1).collect();
    if let Some(q) = legs.iter().find(|q| g.at(q).is_none() || matches!(q, Place::Rail(_, _, c) if c % 6 == 0)) { return Err(format!("there is no {}", q.words())); }
    if legs.iter().enumerate().any(|(i, q)| legs[..i].contains(q)) { return Err("both ends are in one hole".into()); }
    for q in &d.parts { if q.id != p.id { if let Ok(l) = q.legs(d.columns) { if let Some(x) = l.iter().find(|x| legs.contains(&x.1)) { return Err(format!("{} is taken by {}", x.1.words(), q.id)); } } } }
    for w in &d.wires { for s in [&w.from, &w.to] { if let Ok(q) = Place::parse(s) { if legs.contains(&q) && !matches!(q, Place::Lead(..)) { return Err(format!("{} is taken by a wire", q.words())); } } } }
    if let Some(r) = g.body(p) {
        for q in &d.parts { if q.id != p.id { if let Some(t) = g.body(q) { if r.0 + r.2 > t.0 + 12.0 && t.0 + t.2 > r.0 + 12.0 && r.1 + r.3 > t.1 + 12.0 && t.1 + t.3 > r.1 + 12.0 { return Err(format!("{} is in the way", q.id)); } } } }
    }
    Ok(())
}
/// Is a place free for a wire's end?
pub fn free(d: &Doc, q: &Place) -> bool {
    if !matches!(q, Place::Hole(..) | Place::Rail(..)) { return true; }
    !d.wires.iter().any(|w| [&w.from, &w.to].iter().any(|s| Place::parse(s).as_ref() == Ok(q))) && !d.parts.iter().any(|p| p.legs(d.columns).map_or(false, |l| l.iter().any(|x| x.1 == *q)))
}
/// A new wire between two places; Err: why not.
pub fn new_wire(d: &Doc, a: &Place, b: &Place, colour: &str) -> Result<Wire, String> {
    if a == b { return Err("a wire needs two different places".into()); }
    for q in [a, b] { if !free(d, q) { return Err(format!("{} is taken: use another hole of the same column", q.words())); } }
    if a.node() == b.node() { return Err("these two places are joined inside the breadboard already".into()); }
    Ok(Wire { from: a.text(), to: b.text(), color: colour.into(), ..Default::default() })
}
/// The document without the items.
pub fn without(d: &Doc, items: &BTreeSet<Item>) -> Doc {
    let mut o = d.clone();
    let gone = |s: &str| items.iter().any(|i| matches!(i, Item::Part(id) if s.strip_prefix(id.as_str()).map_or(false, |r| r.starts_with('.'))));
    let mut k = 0;
    o.wires.retain(|w| { k += 1; !items.contains(&Item::Wire(k - 1)) && !gone(&w.from) && !gone(&w.to) });
    o.parts.retain(|p| !items.contains(&Item::Part(p.id.clone())));
    o
}

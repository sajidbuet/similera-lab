// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// "Show me" for the lab walkthrough (author's decisions 2026-12-13, replacing the G-05 "Do it" buttons, which let students skip the
// interface): the step's real control pulses with an animated ring and an arrow runs from the step to it, for about 5 s or until the
// control is clicked. The guide leads along the route: when the control is on a ribbon tab that is not open, the tab pulses first, then
// the button; a folded ribbon group pulses before its drop-down item.
// Controls register their rectangle by key while a guide is active (`anchor`), one frame at a time: `ribtab:<tab>`, `rib:<label>` (ribbon
// buttons, also inside a folded group's drop-down), `ribfold:<item label>` (the folded group's button), `nav:<Flow Navigator row>`,
// `tool:<toolbar button>`, `tab:<dock tab title>`, `src:<Sources file name>`.
use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, Rect, Stroke};
use similera_core::lab::Do;
use web_time::Instant;

const ON: &str = "similera_guide_on";
const LIST: &str = "similera_guide_anchors";
/// How long a stage of the guide pulses, in seconds.
pub const SECS: f32 = 5.0;

/// Starts a frame: anchors are collected only while a guide is active.
pub fn begin(ctx: &egui::Context, on: bool) { ctx.data_mut(|d| { d.insert_temp(Id::new(ON), on); d.insert_temp(Id::new(LIST), Vec::<(String, Rect)>::new()); }); }
/// Registers a control's rectangle under its key (nothing happens while no guide is active).
pub fn anchor(ctx: &egui::Context, key: impl FnOnce() -> String, r: Rect) {
    if !ctx.data(|d| d.get_temp::<bool>(Id::new(ON)).unwrap_or(false)) { return; }
    let k = key();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(String, Rect)>>(Id::new(LIST)).push((k, r)));
}
/// The anchors of this frame.
pub fn take(ctx: &egui::Context) -> Vec<(String, Rect)> { ctx.data_mut(|d| d.remove_temp::<Vec<(String, Rect)>>(Id::new(LIST)).unwrap_or_default()) }

/// The routes to a step's control when the lab file gives none: alternatives in order, each a list of keys ending with the control.
pub fn routes_for(d: &Do) -> Vec<Vec<String>> {
    let v = |r: &[&str]| r.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match d {
        Do::NewExample(_) => vec![v(&["ribtab:Home", "rib:New"])],
        Do::Open(f) => vec![vec![format!("src:{f}")]],
        Do::Sim => vec![v(&["nav:Run Simulation"]), v(&["ribtab:Simulation", "rib:Run Simulation"]), v(&["tool:Run Simulation"])],
        // the result of Run Simulation is in the Simulation tab (the Waveform tab is the editor of input waveforms)
        Do::Wave => vec![v(&["tab:Simulation"]), v(&["ribtab:Simulation", "rib:Simulation Results"])],
        Do::Pins => vec![v(&["nav:Pin Assignment"]), v(&["tab:Pin Assignment"])],
        Do::Board => vec![v(&["nav:Board Simulation"]), v(&["tool:Board Simulation"])],
        Do::Bit => vec![v(&["nav:Generate Bitstream"]), v(&["ribtab:Home", "rib:Generate Bitstream"]), v(&["tool:Generate Bitstream"])],
        Do::Detect => vec![v(&["ribtab:Program and Debug", "rib:Detect Board"])],
        Do::Program => vec![v(&["ribtab:Program and Debug", "rib:Program Device"]), v(&["nav:Program Device"])],
    }
}

/// The control the guide points at now: for the first route whose control is on screen, the control; else, for the first route with a
/// visible way in, that way in (the folded group's button, or the ribbon tab). None: nothing of any route is on screen.
pub fn resolve(routes: &[Vec<String>], anchors: &[(String, Rect)]) -> Option<(String, Rect)> {
    let find = |k: &str| anchors.iter().rev().find(|(a, _)| a == k).map(|(a, r)| (a.clone(), *r));
    for r in routes { if let Some(last) = r.last() { if let Some(x) = find(last) { return Some(x); } } }
    for r in routes {
        let Some(last) = r.last() else { continue };
        if let Some(l) = last.strip_prefix("rib:") { if let Some(x) = find(&format!("ribfold:{l}")) { return Some(x); } }
        for k in r.iter().rev().skip(1) { if let Some(x) = find(k) { return Some(x); } }
    }
    None
}

/// A running guide.
#[derive(Clone, Debug)]
pub struct Guide { pub step: String, pub routes: Vec<Vec<String>>, pub from: Rect, pub stage: String, pub since: Instant, pub missing: bool }

impl Guide {
    pub fn new(step: &str, routes: Vec<Vec<String>>, from: Rect) -> Guide { Guide { step: step.into(), routes, from, stage: String::new(), since: Instant::now(), missing: false } }
    /// The control the student must find, in words (the last key of the first route, without its prefix).
    pub fn target_name(&self) -> String { self.routes.first().and_then(|r| r.last()).map_or(String::new(), |k| k.split_once(':').map_or(k.clone(), |(_, n)| n.to_string())) }
}

/// One frame of a guide: finds the control, restarts the timer when the stage changes, draws the ring and the arrow. Returns false when
/// the guide is over (time out, or the final control clicked).
pub fn frame(ctx: &egui::Context, g: &mut Guide, anchors: &[(String, Rect)], accent: Color32) -> bool {
    let Some((key, rect)) = resolve(&g.routes, anchors) else {
        g.missing = true;
        return g.since.elapsed().as_secs_f32() < SECS;
    };
    g.missing = false;
    if key != g.stage { g.stage = key.clone(); g.since = Instant::now(); }
    let t = g.since.elapsed().as_secs_f32();
    let is_final = g.routes.iter().any(|r| r.last() == Some(&key));
    let clicked = ctx.input(|i| i.pointer.primary_released() && i.pointer.interact_pos().map_or(false, |q| rect.contains(q)));
    if t >= SECS || (clicked && is_final) { return false; }
    let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("similera_guide"));
    let pa = ctx.layer_painter(layer);
    draw(&pa, g.from, rect, t, accent);
    ctx.request_repaint();
    true
}

/// The pulse ring around `to` and the arrow from `from` to it; `t`: seconds since the stage started.
pub fn draw(pa: &egui::Painter, from: Rect, to: Rect, t: f32, accent: Color32) {
    let ph = (t * std::f32::consts::TAU / 0.9).sin() * 0.5 + 0.5;
    let a = |x: f32| Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (x.clamp(0.0, 1.0) * 255.0) as u8);
    let ring = to.expand(3.0 + 5.0 * ph);
    pa.rect_stroke(ring, egui::CornerRadius::same(7), Stroke::new(2.5, a(1.0 - 0.6 * ph)), egui::StrokeKind::Outside);
    pa.rect_stroke(to.expand(2.0), egui::CornerRadius::same(6), Stroke::new(2.0, a(1.0)), egui::StrokeKind::Outside);
    // the arrow: from the edge of the step's rectangle towards the control, ending at the ring
    let (p0, p1) = (edge_toward(from, to.center()), edge_toward(ring, from.center()));
    if (p1 - p0).length() < 24.0 { return; }
    let st = Stroke::new(2.5, a(0.95));
    let mid = p0 + (p1 - p0) * 0.5 + perp(p1 - p0) * 0.12;
    let pts: Vec<Pos2> = (0..=20).map(|i| { let s = i as f32 / 20.0; quad(p0, mid, p1, s) }).collect();
    // a dash that runs along the arrow, so the eye follows it
    let n = pts.len() - 1;
    for i in 0..n { let on = ((i as f32 - t * 18.0).rem_euclid(4.0)) < 2.6; if on { pa.line_segment([pts[i], pts[i + 1]], st); } }
    let dir = (p1 - pts[n - 2]).normalized();
    let left = p1 - dir * 12.0 + perp(dir) * 6.0;
    let right = p1 - dir * 12.0 - perp(dir) * 6.0;
    pa.add(egui::Shape::convex_polygon(vec![p1, left, right], a(1.0), Stroke::NONE));
}

fn perp(v: egui::Vec2) -> egui::Vec2 { vec2(-v.y, v.x) }
fn quad(a: Pos2, b: Pos2, c: Pos2, s: f32) -> Pos2 { let u = 1.0 - s; pos2(u * u * a.x + 2.0 * u * s * b.x + s * s * c.x, u * u * a.y + 2.0 * u * s * b.y + s * s * c.y) }
/// The point where the line from the centre of `r` towards `q` leaves `r`.
fn edge_toward(r: Rect, q: Pos2) -> Pos2 {
    let c = r.center(); let d = q - c;
    if d.length() < 1e-3 { return c; }
    let sx = if d.x.abs() > 1e-6 { (r.width() / 2.0) / d.x.abs() } else { f32::INFINITY };
    let sy = if d.y.abs() > 1e-6 { (r.height() / 2.0) / d.y.abs() } else { f32::INFINITY };
    c + d * sx.min(sy).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rc(x: f32) -> Rect { Rect::from_min_size(pos2(x, 0.0), vec2(10.0, 10.0)) }

    /// Show me: the control when it is on screen; else the ribbon tab that leads to it; a folded group's button before its drop-down item;
    /// an alternative route (the Flow Navigator) wins over the ribbon when its row is on screen; nothing on screen gives None.
    #[test]
    fn show_me_resolves_the_route() {
        let prog = routes_for(&Do::Program);
        let a = vec![("ribtab:Program and Debug".to_string(), rc(1.0)), ("ribtab:Home".to_string(), rc(2.0))];
        assert_eq!(resolve(&prog, &a).map(|x| x.0), Some("ribtab:Program and Debug".into()), "the tab first");
        let b = vec![("ribtab:Program and Debug".to_string(), rc(1.0)), ("rib:Program Device".to_string(), rc(3.0))];
        assert_eq!(resolve(&prog, &b).map(|x| x.0), Some("rib:Program Device".into()), "then the button");
        let c = vec![("ribtab:Program and Debug".to_string(), rc(1.0)), ("ribfold:Program Device".to_string(), rc(4.0))];
        assert_eq!(resolve(&prog, &c).map(|x| x.0), Some("ribfold:Program Device".into()), "a folded group before its item");
        let sim = routes_for(&Do::Sim);
        let d = vec![("ribtab:Simulation".to_string(), rc(1.0)), ("nav:Run Simulation".to_string(), rc(5.0))];
        assert_eq!(resolve(&sim, &d).map(|x| x.0), Some("nav:Run Simulation".into()));
        assert!(resolve(&sim, &[]).is_none());
        assert_eq!(resolve(&routes_for(&Do::Open("led4.v".into())), &[("src:led4.v".to_string(), rc(6.0))]).map(|x| x.0), Some("src:led4.v".into()));
        assert_eq!(Guide::new("a3", sim, rc(0.0)).target_name(), "Run Simulation");
    }

    /// The arrow's ends sit on the edges of the two rectangles.
    #[test]
    fn arrow_ends_on_the_edges() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 20.0));
        let p = edge_toward(r, pos2(500.0, 10.0));
        assert!((p.x - 100.0).abs() < 0.01 && (p.y - 10.0).abs() < 0.01);
        let q = edge_toward(r, pos2(50.0, 300.0));
        assert!((q.y - 20.0).abs() < 0.01);
    }
}

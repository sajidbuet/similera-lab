// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-04 (report 64, row S2): the State Machines tab. The machines similera_core::fsmview reads from the design sources (the editor's text,
// unsaved changes included: no synthesis is needed), one at a time: the states as boxes on an ellipse with the reset state at the top (double border and a
// reset arrow), the transitions as arrows (a loop for a state that stays) labelled with their conditions, and a transition table below. A click
// on a state selects it and highlights its transitions; a double click, or a click on a table row, opens the source line.
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use similera_core::fsmview::{self, Fsm};

#[derive(Default)]
pub struct State {
    pub machines: Vec<Fsm>,
    pub sel: usize,
    pub sel_state: Option<String>,
    pub show_stays: bool,
    pub labels: bool,
    /// a hash of the texts the machines were read from
    seen: u64,
    pub reads: u32,
    /// for the scripted checks: the centre of each state drawn in the last frame
    pub probe: Vec<(String, Pos2)>,
}

/// What the tab asks the shell to do.
#[derive(Default)]
pub struct Out { pub jump: Option<(String, usize)> }

fn hash(docs: &[(String, String)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    docs.hash(&mut h);
    h.finish()
}

impl State {
    pub fn new() -> State { State { labels: true, show_stays: true, ..Default::default() } }

    /// Reads the machines again when the texts changed (cheap: a scan of the sources).
    pub fn refresh(&mut self, docs: &[(String, String)]) {
        let h = hash(docs);
        if h == self.seen && self.reads > 0 { return; }
        let keep = self.machines.get(self.sel).map(|f| (f.module.clone(), f.state.clone()));
        self.machines = fsmview::extract(docs);
        self.sel = keep.and_then(|k| self.machines.iter().position(|f| (f.module.clone(), f.state.clone()) == k)).unwrap_or(0);
        if let (Some(s), Some(f)) = (&self.sel_state, self.machines.get(self.sel)) { if !f.states.iter().any(|x| &x.0 == s) { self.sel_state = None; } }
        self.seen = h;
        self.reads += 1;
    }

    /// For the scripted checks: `fsm[reads=n n=machines sel=module.state states=n edges=n sel_state=s probe=NAME@x:y,...]`.
    pub fn debug(&self) -> String {
        match self.machines.get(self.sel) {
            None => format!("fsm[reads={} n=0]", self.reads),
            Some(f) => format!("fsm[reads={} n={} sel={}.{} states={} edges={} reset={} sel_state={} probe={}]", self.reads, self.machines.len(), f.module, f.state, f.states.len(), f.edges.len(),
                f.reset_state().unwrap_or("-"), self.sel_state.as_deref().unwrap_or("-"), self.probe.iter().map(|(n, p)| format!("{n}@{:.0}:{:.0}", p.x, p.y)).collect::<Vec<_>>().join(",")),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> Out {
        let mut out = Out::default();
        self.probe.clear();
        if self.machines.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("No state machine found in the design files.").color(p.text));
            ui.label(RichText::new("Recognised: a register assigned with <= in a clocked block and used as the selector of a case statement (two-process style with a next-state signal, or one process). States come from an enum type or from the case labels.").color(p.dim));
            return out;
        }
        self.sel = self.sel.min(self.machines.len() - 1);
        // toolbar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("Machine").color(p.dim));
            let cur = &self.machines[self.sel];
            egui::ComboBox::from_id_salt("fsm_pick").selected_text(format!("{}.{}", cur.module, cur.state)).show_ui(ui, |ui| {
                for (i, f) in self.machines.iter().enumerate() {
                    if ui.selectable_label(i == self.sel, format!("{}.{}  ({} states, {})", f.module, f.state, f.states.len(), f.file)).clicked() { self.sel = i; self.sel_state = None; }
                }
            });
            ui.checkbox(&mut self.labels, "Conditions on arrows");
            ui.checkbox(&mut self.show_stays, "Show stays");
        });
        let f = self.machines[self.sel].clone();
        ui.horizontal_wrapped(|ui| {
            let mut t = format!("{} in {} (case at line {})", if f.next.is_some() { "two processes" } else { "one process" }, f.file, f.line);
            if let Some(n) = &f.next { t.push_str(&format!("; next state: {n}")); }
            if let Some((c, s)) = &f.reset { t.push_str(&format!("; reset to {s} when {c}")); }
            if let Some(e) = &f.enable { t.push_str(&format!("; moves only when {e}")); }
            ui.label(RichText::new(t).color(p.dim));
        });
        for n in &f.notes { ui.label(RichText::new(format!("Note: {n}")).color(p.warn)); }
        // diagram (top) and table (bottom)
        let avail = ui.available_size();
        let table_h = (avail.y * 0.32).clamp(90.0, 260.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(avail.x, (avail.y - table_h - 8.0).max(160.0)), Sense::click());
        crate::a11y::name(&resp, "State diagram", true);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, p.editor);
        let n = f.states.len().max(1);
        let c = rect.center();
        let font = FontId::proportional(13.0);
        let small = FontId::proportional(11.0);
        // a rounded box per state, as wide as its name
        let sizes: Vec<Vec2> = f.states.iter().map(|s| { let g = painter.layout_no_wrap(s.0.clone(), font.clone(), p.text); vec2(g.size().x + 22.0, 34.0) }).collect();
        let maxw = sizes.iter().map(|s| s.x).fold(60.0f32, f32::max);
        // an ellipse that uses the width and the height of the canvas (room for loops and labels around it)
        let rx = (rect.width() * 0.5 - maxw * 0.5 - 70.0).max(40.0);
        let ry = (rect.height() * 0.5 - 17.0 - 34.0).max(30.0);
        // the reset state at the top, the others clockwise in source order
        let start = f.reset_state().and_then(|r| f.states.iter().position(|s| s.0 == r)).unwrap_or(0);
        let pos_of = |i: usize| -> Pos2 {
            let k = (i + n - start) % n;
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / n as f32;
            c + vec2(a.cos() * rx, a.sin() * ry)
        };
        let boxes: Vec<Rect> = (0..f.states.len()).map(|i| Rect::from_center_size(pos_of(i), sizes[i])).collect();
        // where the line from the centre of box i towards q leaves the box
        let edge_pt = |i: usize, q: Pos2| -> Pos2 {
            let r = boxes[i];
            let d = q - r.center();
            if d.length() < 1e-3 { return r.center(); }
            let s = (r.width() * 0.5 / d.x.abs().max(1e-3)).min(r.height() * 0.5 / d.y.abs().max(1e-3));
            r.center() + d * s
        };
        let idx = |name: &str| f.states.iter().position(|s| s.0 == name);
        let pointer = resp.hover_pos();
        let mut hover_edge: Option<String> = None;
        // transitions
        for e in &f.edges {
            let (Some(a), Some(b)) = (idx(&e.from), idx(&e.to)) else { continue };
            let hot = self.sel_state.as_deref().map_or(false, |s| s == e.from || s == e.to);
            let col = if hot { p.accent } else { p.dim };
            let stroke = Stroke::new(if hot { 2.0 } else { 1.3 }, col);
            let label = if e.cond.is_empty() { String::new() } else { short(&e.cond, 30) };
            if a == b {
                if !self.show_stays { continue; }
                // a loop on the outer side of the box
                let pc = boxes[a].center();
                let dir = (pc - c).normalized();
                let dir = if dir.length() < 0.5 { vec2(0.0, -1.0) } else { dir };
                let anchor = edge_pt(a, pc + dir * 1000.0);
                let lc = anchor + dir * 11.0;
                let pts: Vec<Pos2> = (0..=24).map(|k| { let t = k as f32 / 24.0 * std::f32::consts::TAU; lc + vec2(t.cos(), t.sin()) * 11.0 }).collect();
                painter.add(Shape::line(pts, stroke));
                if self.labels && !label.is_empty() {
                    let g = painter.layout_no_wrap(label.clone(), small.clone(), col);
                    let at = lc + dir * (14.0 + g.size().x * 0.5 * dir.x.abs() + g.size().y * 0.5 * dir.y.abs());
                    painter.galley(at - g.size() * 0.5, g, col);
                }
                if pointer.map_or(false, |q| q.distance(lc) < 14.0) { hover_edge = Some(edge_tip(e)); }
                continue;
            }
            let (ca, cb) = (boxes[a].center(), boxes[b].center());
            // bend to the right when the opposite transition exists too
            let both = f.edges.iter().any(|x| x.from == e.to && x.to == e.from);
            let d = (cb - ca).normalized();
            let nrm = vec2(-d.y, d.x);
            let bend = if both { nrm * 22.0 } else { Vec2::ZERO };
            let mid = ca + (cb - ca) * 0.5 + bend;
            let s = edge_pt(a, mid);
            let t = edge_pt(b, mid);
            let curve: Vec<Pos2> = (0..=20).map(|k| { let u = k as f32 / 20.0; let a1 = s + (mid - s) * u; let b1 = mid + (t - mid) * u; a1 + (b1 - a1) * u }).collect();
            painter.add(Shape::line(curve.clone(), stroke));
            let tip = t;
            let back = (curve[curve.len() - 1] - curve[curve.len() - 3]).normalized();
            let side = vec2(-back.y, back.x);
            painter.add(Shape::convex_polygon(vec![tip, tip - back * 9.0 + side * 4.5, tip - back * 9.0 - side * 4.5], col, Stroke::NONE));
            if self.labels && !label.is_empty() {
                let g = painter.layout_no_wrap(label.clone(), small.clone(), col);
                // the label at the middle of the curve (u = 0.5 of the quadratic), on a plate so the line does not cross the text
                let at = curve[10];
                painter.rect_filled(Rect::from_center_size(at, g.size() + vec2(6.0, 2.0)), CornerRadius::same(3), p.editor);
                painter.galley(at - g.size() * 0.5, g, col);
            }
            if pointer.map_or(false, |q| curve.iter().any(|x| x.distance(q) < 6.0)) { hover_edge = Some(edge_tip(e)); }
        }
        // reset arrow
        if let Some(r) = f.reset_state().and_then(|r| idx(r)) {
            let bx = boxes[r];
            let to = pos2(bx.left() - 2.0, bx.center().y);
            let from = to - vec2(42.0, 0.0);
            painter.line_segment([from, to], Stroke::new(1.5, p.text));
            painter.add(Shape::convex_polygon(vec![to, to - vec2(9.0, -4.5), to - vec2(9.0, 4.5)], p.text, Stroke::NONE));
            painter.text(from - vec2(4.0, 0.0), Align2::RIGHT_CENTER, f.reset.as_ref().map_or("reset".to_string(), |x| short(&x.0, 16)), small.clone(), p.text);
        }
        // states
        let mut clicked_state: Option<String> = None;
        for (i, s) in f.states.iter().enumerate() {
            let bx = boxes[i];
            self.probe.push((s.0.clone(), bx.center()));
            let sel = self.sel_state.as_deref() == Some(s.0.as_str());
            let fill = if sel { p.accent } else { p.raised };
            let ink = if sel { p.editor } else { p.text };
            painter.rect_filled(bx, CornerRadius::same(10), fill);
            painter.rect_stroke(bx, CornerRadius::same(10), Stroke::new(1.5, if sel { p.accent } else { p.text }), egui::StrokeKind::Inside);
            if f.reset_state() == Some(s.0.as_str()) { painter.rect_stroke(bx.shrink(3.5), CornerRadius::same(7), Stroke::new(1.0, ink), egui::StrokeKind::Inside); }
            painter.text(bx.center() - vec2(0.0, if s.1.is_some() { 5.0 } else { 0.0 }), Align2::CENTER_CENTER, &s.0, font.clone(), ink);
            if let Some(v) = s.1 { painter.text(bx.center() + vec2(0.0, 10.0), Align2::CENTER_CENTER, format!("{v}"), FontId::proportional(9.5), if sel { p.editor } else { p.dim }); }
            if pointer.map_or(false, |q| bx.contains(q)) {
                hover_edge = Some(format!("{}{}\n{} transition(s) out", s.0, s.1.map_or(String::new(), |v| format!(" = {v}")), f.edges.iter().filter(|e| e.from == s.0).count()));
                if resp.clicked() { clicked_state = Some(s.0.clone()); }
                if resp.double_clicked() && s.2 > 0 { out.jump = Some((f.file.clone(), s.2)); }
            }
        }        if resp.clicked() { self.sel_state = clicked_state; }
        if let Some(t) = hover_edge { let _ = resp.clone().on_hover_text_at_pointer(t); }
        painter.text(rect.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, "click a state to highlight its transitions; double-click opens its case item", FontId::proportional(11.0), p.dim);
        // transition table
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("fsm_table").max_height(table_h).show(ui, |ui| {
            egui::Grid::new("fsm_rows").striped(true).num_columns(4).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
                for h in ["From", "To", "Condition", "Line"] { ui.label(RichText::new(h).strong().color(p.text)); }
                ui.end_row();
                for e in &f.edges {
                    if e.from == e.to && !self.show_stays { continue; }
                    let hot = self.sel_state.as_deref().map_or(false, |s| s == e.from || s == e.to);
                    let col = if hot { p.accent } else { p.text };
                    ui.label(RichText::new(&e.from).monospace().color(col));
                    ui.label(RichText::new(&e.to).monospace().color(col));
                    ui.label(RichText::new(if e.cond.is_empty() { "always".to_string() } else { e.cond.clone() }).monospace().color(if e.cond.is_empty() { p.dim } else { col }));
                    if e.line > 0 {
                        let r = ui.link(format!("{}:{}", f.file, e.line));
                        crate::a11y::name(&r, &format!("{} to {} at line {}", e.from, e.to, e.line), true);
                        if r.clicked() { out.jump = Some((f.file.clone(), e.line)); }
                    } else { ui.label(RichText::new("-").color(p.dim)); }
                    ui.end_row();
                }
            });
        });
        out
    }
}

fn short(s: &str, n: usize) -> String { if s.chars().count() <= n { s.to_string() } else { format!("{}...", s.chars().take(n - 3).collect::<String>()) } }

fn edge_tip(e: &similera_core::fsmview::Edge) -> String {
    format!("{} -> {}\nwhen {}{}", e.from, e.to, if e.cond.is_empty() { "always" } else { &e.cond }, if e.line > 0 { format!("\nline {}", e.line) } else { String::new() })
}


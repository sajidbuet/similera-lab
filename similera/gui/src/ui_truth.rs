// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The Truth Table window (2.0.0 phase 9f, R4): the truth table of a module of the project, the Karnaugh map of one output with its groups, and the
// formula. The module is simulated (`similera_core::truth`); in the browser the simulation Worker does it.
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use similera_core::project::Project;
use similera_core::truth::{self, gray, Term, Truth};
use crate::{a11y, theme::Palette};

pub const TITLE: &str = "Truth Table";

#[derive(Default)]
pub struct State { pub open: bool, module: String, out: usize, run: bool, job: Option<Receiver<Result<Truth, String>>>, result: Option<Result<Truth, String>>, /* the row under the pointer, in the table or in the map */ hot: Option<usize> }

impl State {
    /// Opens the window on the module shown before, else on the first one that can have a table, and makes the table.
    pub fn show(&mut self, p: &Project) {
        let all = truth::modules(p);
        if !all.contains(&self.module) { self.module = all.iter().find(|m| truth::bits(p, m).is_ok()).or(all.first()).cloned().unwrap_or_default(); self.out = 0; }
        self.open = true; self.run = true;
    }
    /// The shell saved the files: simulate.
    pub fn start(&mut self, ctx: &egui::Context, dir: &Path, tools: similera_core::bundle::Tools) {
        let (tx, rx) = channel();
        self.job = Some(rx); self.result = None;
        let (ctx, module) = (ctx.clone(), self.module.clone());
        #[cfg(target_arch = "wasm32")]
        { let _ = tools; similera_core::webclient::start_truth(std::sync::Arc::new(move || ctx.request_repaint()), dir, &module, Box::new(move |r| { let _ = tx.send(r); })); }
        #[cfg(not(target_arch = "wasm32"))]
        { let dir = dir.to_path_buf(); similera_core::task::spawn(move || { let r = Project::load(&dir).and_then(|p| truth::run(&p, &module, &tools)); let _ = tx.send(r); ctx.request_repaint(); }); }
    }
    pub fn state_line(&self) -> String {
        format!("truth[open={} module={} {}]", self.open, self.module, match &self.result { None => "none".into(), Some(Err(e)) => format!("error={}", e.replace(' ', "_")), Some(Ok(t)) => format!("rows={} formula={}", t.rows.len(), t.terms(self.out).map_or("-".into(), |x| t.formula(&x)).replace(' ', "")) })
    }
}

/// The colour of a group and of its term in the formula (they repeat after six).
fn group_colour(p: &Palette, k: usize) -> Color32 {
    let dark = [(86, 180, 233), (230, 159, 0), (0, 190, 140), (220, 130, 180), (240, 228, 66), (235, 110, 60)];
    let light = [(0, 90, 160), (170, 95, 0), (0, 115, 80), (160, 60, 120), (120, 105, 0), (180, 60, 0)];
    let c = if p.dark { dark } else { light }[k % 6];
    Color32::from_rgb(c.0, c.1, c.2)
}

/// The runs of neighbours among the places `on` of a map's side (a group over the edge is two runs).
fn runs(on: &[bool]) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = vec![];
    for (i, x) in on.iter().enumerate() { if *x { match v.last_mut() { Some(l) if l.1 + 1 == i => l.1 = i, _ => v.push((i, i)) } } }
    v
}

/// How deep each group is drawn in its cells: only groups that share a cell differ, so that their borders do not lie on each other.
fn depths(terms: &[Term]) -> Vec<usize> {
    let mut v: Vec<usize> = vec![];
    for (i, t) in terms.iter().enumerate() {
        let near: Vec<usize> = (0..i).filter(|j| (terms[*j].value ^ t.value) & !(terms[*j].free | t.free) == 0).map(|j| v[j]).collect();
        v.push((0..=i).find(|d| !near.contains(d)).unwrap_or(0));
    }
    v
}

/// The height of a table row and the side of a map's cell.
const ROW_H: f32 = 25.0;
const CELL: f32 = 46.0;

/// A panel for the table, the map or the formula.
fn card(p: &Palette) -> egui::Frame { egui::Frame::new().fill(p.editor).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(12)) }

fn map(ui: &mut Ui, p: &Palette, t: &Truth, k: usize, terms: &[Term], hot: &mut Option<usize>, was: Option<usize>) {
    let Some((side, top)) = t.map_split() else { return };
    let (rows, cols) = (gray(side), gray(top));
    let bits = |v: usize, n: usize| (0..n).map(|b| if v >> (n - 1 - b) & 1 == 1 { '1' } else { '0' }).collect::<String>();
    let names = (t.inputs[..side].join(" "), t.inputs[side..].join(" "));
    let (f, strong) = (FontId::monospace(13.0), FontId::monospace(13.5));
    let wide = |s: &str| ui.painter().layout_no_wrap(s.to_string(), strong.clone(), p.text).size().x;
    let left = (wide(&names.0) + 14.0).max(wide(&bits(0, side)) + 20.0);
    let head = 46.0;
    let (w, h) = (CELL * cols.len() as f32, CELL * rows.len() as f32);
    let (r, resp) = ui.allocate_exact_size(vec2(left + w + 2.0, head + h + 2.0), Sense::hover());
    let cells: Vec<String> = rows.iter().map(|a| cols.iter().map(|b| t.rows[a << top | b][k].to_string()).collect::<Vec<_>>().join(" ")).collect();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, format!("Karnaugh map of {}, rows {}, columns {}: {}", t.outputs[k], names.0, names.1, cells.join("; "))));
    let q = ui.painter_at(r.expand(2.0));
    let o = r.min + vec2(left, head);
    // the names of the sides: the rows' at the left of the head, the columns' over the columns
    q.text(pos2(r.left(), o.y - 7.0), Align2::LEFT_BOTTOM, &names.0, strong.clone(), p.text);
    q.text(pos2(o.x + w * 0.5, r.top()), Align2::CENTER_TOP, &names.1, strong, p.text);
    for (x, c) in cols.iter().enumerate() { q.text(pos2(o.x + (x as f32 + 0.5) * CELL, o.y - 7.0), Align2::CENTER_BOTTOM, bits(*c, top), f.clone(), p.dim); }
    let grid = Rect::from_min_size(o, vec2(w, h));
    q.rect_filled(grid, CornerRadius::same(6), p.panel);
    let over = resp.hover_pos().filter(|m| grid.contains(*m)).map(|m| (((m.x - o.x) / CELL) as usize, ((m.y - o.y) / CELL) as usize));
    if let Some((x, y)) = over { if x < cols.len() && y < rows.len() { *hot = Some(rows[y] << top | cols[x]); } }
    // the groups under the figures
    for ((i, m), depth) in terms.iter().enumerate().zip(depths(terms)) {
        let col = group_colour(p, i);
        let ys: Vec<bool> = rows.iter().map(|a| a << top & !m.free & !((1 << top) - 1) == m.value & !((1 << top) - 1)).collect();
        let xs: Vec<bool> = cols.iter().map(|b| b & !m.free & ((1 << top) - 1) == m.value & ((1 << top) - 1)).collect();
        let inset = 4.0 + (depth % 4) as f32 * 3.0;
        for (y0, y1) in runs(&ys) { for (x0, x1) in runs(&xs) {
            let b = Rect::from_min_max(o + vec2(x0 as f32 * CELL, y0 as f32 * CELL), o + vec2((x1 + 1) as f32 * CELL, (y1 + 1) as f32 * CELL)).shrink(inset);
            q.rect_filled(b, CornerRadius::same(9), col.gamma_multiply(0.18));
            q.rect_stroke(b, CornerRadius::same(9), Stroke::new(2.0, col), StrokeKind::Inside);
        } }
    }
    let line = Stroke::new(1.0, p.border);
    for x in 1..cols.len() { q.vline(o.x + x as f32 * CELL, grid.y_range(), line); }
    for y in 1..rows.len() { q.hline(grid.x_range(), o.y + y as f32 * CELL, line); }
    q.rect_stroke(grid, CornerRadius::same(6), line, StrokeKind::Outside);
    for (y, a) in rows.iter().enumerate() {
        q.text(pos2(o.x - 9.0, o.y + (y as f32 + 0.5) * CELL), Align2::RIGHT_CENTER, bits(*a, side), f.clone(), p.dim);
        for (x, b) in cols.iter().enumerate() {
            let c = Rect::from_min_size(o + vec2(x as f32 * CELL, y as f32 * CELL), vec2(CELL, CELL));
            if was == Some(a << top | b) { q.rect_stroke(c, CornerRadius::same(4), Stroke::new(2.0, p.accent), StrokeKind::Inside); }
            let v = t.rows[a << top | b][k];
            q.text(c.center(), Align2::CENTER_CENTER, v, FontId::monospace(if v == '0' { 15.0 } else { 18.0 }), if v == '0' { p.dim.gamma_multiply(0.75) } else { p.text });
        }
    }
}

/// The widths of the columns: every input, then every output.
fn columns(ui: &Ui, p: &Palette, t: &Truth) -> Vec<f32> {
    t.inputs.iter().chain(&t.outputs).map(|s| (ui.painter().layout_no_wrap(s.clone(), FontId::monospace(13.5), p.text).size().x + 22.0).max(40.0)).collect()
}

/// The table: inputs, a line, outputs. The chosen output has a tinted column; a click on an output's name chooses it; the row under the pointer and
/// the cell of the map belong together.
fn table(ui: &mut Ui, p: &Palette, t: &Truth, out: &mut usize, hot: &mut Option<usize>, was: Option<usize>, max_h: f32) {
    let (n, w) = (t.inputs.len(), columns(ui, p, t));
    let left: Vec<f32> = w.iter().enumerate().map(|(i, _)| w[..i].iter().sum::<f32>() + if i >= n { 8.0 } else { 0.0 }).collect();
    let total = w.iter().sum::<f32>() + 8.0;
    let split = w[..n].iter().sum::<f32>() + 4.0;
    let k = *out;
    let tint = |q: &egui::Painter, r: Rect| { q.rect_filled(Rect::from_min_size(pos2(r.left() + left[n + k], r.top()), vec2(w[n + k], r.height())), CornerRadius::ZERO, p.accent_soft); q.vline(r.left() + split, r.y_range(), Stroke::new(1.0, p.border)); };
    egui::ScrollArea::horizontal().id_salt("truth_wide").auto_shrink([true, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (h, _) = ui.allocate_exact_size(vec2(total, ROW_H + 4.0), Sense::hover());
        tint(ui.painter(), h);
        for (i, s) in t.inputs.iter().chain(&t.outputs).enumerate() {
            let c = Rect::from_min_size(pos2(h.left() + left[i], h.top()), vec2(w[i], h.height()));
            let mut col = if i < n { p.dim } else { p.text };
            if i >= n {
                let r = ui.interact(c, ui.id().with(("truth_out", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show the map and the formula of this output");
                a11y::name(&r, &format!("Output {s}"), true);
                if r.clicked() { *out = i - n; }
                if r.has_focus() { ui.painter().rect_stroke(c.shrink(1.0), CornerRadius::same(4), Stroke::new(2.0, p.accent), StrokeKind::Inside); }
                if i - n == k || r.hovered() { col = p.accent; }
            }
            ui.painter().text(c.center(), Align2::CENTER_CENTER, s, FontId::monospace(13.5), col);
        }
        ui.painter().hline(h.x_range(), h.bottom(), Stroke::new(1.0, p.border));
        egui::ScrollArea::vertical().id_salt("truth_table").max_height(max_h).auto_shrink([true, true]).show_rows(ui, ROW_H, t.rows.len(), |ui, range| for i in range {
            let r = &t.rows[i];
            let (q, resp) = ui.allocate_exact_size(vec2(total, ROW_H), Sense::hover());
            let bit = |b: usize| if i >> (n - 1 - b) & 1 == 1 { '1' } else { '0' };
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{}: {}", (0..n).map(|b| format!("{} {}", t.inputs[b], bit(b))).collect::<Vec<_>>().join(", "), r.iter().enumerate().map(|(j, c)| format!("{} {c}", t.outputs[j])).collect::<Vec<_>>().join(", "))));
            let pt = ui.painter();
            if i % 2 == 1 { pt.rect_filled(q, CornerRadius::ZERO, p.panel); }
            tint(pt, q);
            if resp.hovered() { *hot = Some(i); }
            if was == Some(i) { pt.rect_stroke(q.shrink(1.0), CornerRadius::same(4), Stroke::new(1.5, p.accent), StrokeKind::Inside); }
            for j in 0..w.len() {
                let v = if j < n { bit(j) } else { r[j - n] };
                let c = pos2(q.left() + left[j] + w[j] * 0.5, q.center().y);
                pt.text(c, Align2::CENTER_CENTER, v, FontId::monospace(14.0), if v == '0' { p.dim.gamma_multiply(0.75) } else if j == n + k { p.accent } else { p.text });
            }
        });
    });
}

fn formula(ui: &mut Ui, p: &Palette, t: &Truth, k: usize, terms: &[Term]) {
    // each term in the colour of its group; a term is never broken over two lines
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
        let say = |ui: &mut Ui, s: String, c: Color32| ui.add(egui::Label::new(RichText::new(s).monospace().size(15.0).color(c)).extend());
        say(ui, format!("{} =", t.outputs[k]), p.text);
        if terms.is_empty() { say(ui, "0".into(), p.text); }
        for (i, m) in terms.iter().enumerate() {
            let one = t.formula(&[*m]);
            let (one, col) = (if terms.len() > 1 && one.contains('&') { format!("({one})") } else { one }, if t.map_split().is_some() { group_colour(p, i) } else { p.text });
            // "or" stays with the term after it
            let mut job = egui::text::LayoutJob::default();
            let f = |c| egui::TextFormat { font_id: FontId::monospace(15.0), color: c, ..Default::default() };
            if i > 0 { job.append("| ", 0.0, f(p.dim)); }
            job.append(&one, 0.0, f(col));
            ui.add(egui::Label::new(job).extend());
        }
    });
}

/// The right side: the map and the formula of one output.
fn detail(ui: &mut Ui, p: &Palette, t: &Truth, k: usize, hot: &mut Option<usize>, was: Option<usize>) {
    let terms = t.terms(k);
    match &terms {
        Some(x) if t.map_split().is_some() => { map(ui, p, t, k, x, hot, was); ui.add_space(12.0); }
        Some(_) => { ui.add(egui::Label::new(RichText::new(format!("A Karnaugh map is drawn for 2 to {} input bits.", truth::MAX_MAP)).color(p.dim)).wrap()); ui.add_space(8.0); }
        None => { ui.add(egui::Label::new(RichText::new(format!("A formula is made for up to {} input bits.", truth::MAX_FORMULA)).color(p.dim)).wrap()); }
    }
    if let Some(x) = &terms { formula(ui, p, t, k, x); }
    if t.rows.iter().any(|r| r[k] == 'x') { ui.add_space(8.0); ui.add(egui::Label::new(RichText::new("x: the module gives no value here. The groups may use such a row or leave it out.").color(p.dim).small()).wrap()); }
}

/// Draws the window. True when the shell must save the project's files and call `start`.
pub fn show(ctx: &egui::Context, p: &Palette, st: &mut State, proj: &Project) -> bool {
    if !st.open { return false; }
    if let Some(rx) = &st.job { if let Ok(r) = rx.try_recv() { if let Ok(t) = &r { st.out = st.out.min(t.outputs.len() - 1); } st.result = Some(r); st.job = None; } }
    let mut open = !crate::esc_top(ctx, TITLE);
    let screen = ctx.content_rect();
    let max_w = (screen.width() - 40.0).min(900.0);
    let max_h = (screen.height() - 190.0).max(120.0);
    egui::Window::new(TITLE).id(egui::Id::new(TITLE)).open(&mut open).collapsible(false).resizable(false).constrain_to(screen.shrink(8.0)).default_pos(pos2(screen.center().x - (max_w * 0.5).min(330.0), screen.top() + (screen.height() * 0.16).min(150.0))).show(ctx, |ui| {
        ui.set_max_width(max_w);
        let busy = st.job.is_some();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Module").color(p.dim));
            let before = st.module.clone();
            let c = egui::ComboBox::from_id_salt("truth_module").width(180.0_f32.min(max_w - 130.0)).selected_text(before.as_str()).show_ui(ui, |ui| for m in truth::modules(proj) { ui.selectable_value(&mut st.module, m.clone(), m); });
            c.response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Module of the truth table"));
            if st.module != before { st.out = 0; st.run = true; }
            if crate::wave::wave_bar::icon_btn(ui, p, crate::icons::Icon::Rotate, false, !busy, false, "Make again", "Make again: save the files and simulate the module again").clicked() { st.run = true; }
            if busy { ui.spinner(); }
        });
        ui.add_space(6.0);
        let (was, mut hot) = (st.hot, None);
        match &st.result {
            None => { ui.set_min_size(vec2(max_w.min(420.0), 120.0)); ui.label(RichText::new(if busy { "Simulating the module for every input ..." } else { "" }).color(p.dim)); }
            Some(Err(e)) => { ui.set_width(max_w.min(520.0)); crate::ui_wizard::note(ui, p, Some(false), e); }
            Some(Ok(t)) => {
                let k = st.out;
                let need = columns(ui, p, t).iter().sum::<f32>() + 50.0;
                let maps = t.map_split().map_or(300.0, |(a, b)| (CELL * (1 << b) as f32 + 60.0 + 9.0 * t.inputs[..a].join(" ").len() as f32).max(320.0)) + 26.0;
                if max_w >= 320.0 + maps {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let w = need.min(max_w - maps - 10.0);
                        ui.vertical(|ui| { ui.set_max_width(w); card(p).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| table(ui, p, t, &mut st.out, &mut hot, was, max_h - 60.0)); });
                        // a wide formula takes the room that the table leaves
                        let r = (max_w - w - 10.0).min(maps.max(430.0)) - 26.0;
                        ui.vertical(|ui| card(p).show(ui, |ui| { ui.set_width(r); egui::ScrollArea::vertical().id_salt("truth_map").max_height(max_h - 24.0).show(ui, |ui| detail(ui, p, t, k, &mut hot, was)); }));
                    });
                } else {
                    egui::ScrollArea::vertical().id_salt("truth_all").max_height(max_h).show(ui, |ui| {
                        ui.set_width(max_w - 12.0);
                        card(p).show(ui, |ui| { ui.set_width(max_w - 40.0); egui::ScrollArea::horizontal().id_salt("truth_map").show(ui, |ui| detail(ui, p, t, k, &mut hot, was)); });
                        ui.add_space(8.0);
                        card(p).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| table(ui, p, t, &mut st.out, &mut hot, was, f32::INFINITY));
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Copy table").on_hover_text("The whole table as text, for a report").clicked() { crate::export::copy_text(ui.ctx(), t.text()); }
                    if let Some(x) = t.terms(k) {
                        let line = format!("assign {} = {};", t.outputs[k], t.formula(&x));
                        if ui.button("Copy formula").on_hover_text(&line).clicked() { crate::export::copy_text(ui.ctx(), line.clone()); }
                    }
                });
            }
        }
        if hot != was { st.hot = hot; ui.ctx().request_repaint(); }
    });
    st.open &= open;
    std::mem::take(&mut st.run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_over_the_edge_are_two_runs() {
        assert_eq!(runs(&[true, false, false, true]), [(0, 0), (3, 3)]);
        assert_eq!(runs(&[false, true, true, false]), [(1, 2)]);
        assert_eq!(runs(&[true; 4]), [(0, 3)]);
    }

    #[test]
    fn only_groups_that_share_a_cell_differ_in_depth() {
        let t = |value, free| Term { value, free };
        assert_eq!(depths(&[t(7, 0), t(4, 0), t(2, 0), t(1, 0)]), [0, 0, 0, 0]);
        assert_eq!(depths(&[t(6, 1), t(5, 2), t(3, 4)]), [0, 1, 2]);
        assert_eq!(depths(&[t(0, 1), t(6, 1), t(4, 2)]), [0, 0, 1]);
    }

    /// The window with a result, wide and on a phone: the map is described for a screen reader, and the formula is there.
    #[test]
    fn the_window_shows_map_and_formula() {
        let led4 = Project::load(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/led4")).unwrap();
        let t = Truth { module: "led4".into(), inputs: vec!["a".into(), "b".into(), "c".into()], outputs: vec!["y".into(), "z".into()], rows: (0..8usize).map(|i| vec![if i.count_ones() > 1 { '1' } else { '0' }, if i & 1 == 0 { '1' } else { 'x' }]).collect() };
        let mut st = State::default();
        st.show(&led4);
        assert_eq!((st.module.as_str(), st.run), ("led4", true));
        st.result = Some(Ok(t));
        for size in [vec2(1280.0, 800.0), vec2(390.0, 700.0)] {
            for (out, want) in [(0, "0 0 1 0; 0 1 1 1"), (1, "1 x x 1; 1 x x 1")] {
                st.out = out;
                let ctx = egui::Context::default(); ctx.enable_accesskit();
                let mut names: Vec<String> = vec![];
                for _ in 0..3 {
                    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), size)), ..Default::default() };
                    let mut o = ctx.run_ui(input, |ui| { show(ui.ctx(), &crate::theme::palette(true), &mut st, &led4); });
                    o.textures_delta.clear();
                    names = o.platform_output.accesskit_update.map(|u| u.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(str::to_string)).collect()).unwrap_or(names);
                }
                assert!(names.iter().any(|n| n.contains("Karnaugh map of") && n.contains(want)), "{size:?} {names:?}");
                assert!(names.iter().any(|n| n == "Module of the truth table") && names.iter().any(|n| n == "Copy formula") && names.iter().any(|n| n == "Output z"), "{names:?}");
                assert!(names.iter().any(|n| n == "a 0, b 1, c 1: y 1, z x"), "a row is read as names and values: {names:?}");
                if out == 0 { assert!(names.iter().any(|n| n == "(a & b)"), "{names:?}"); } else { assert!(names.iter().any(|n| n.starts_with("x: the module")), "{names:?}"); }
            }
        }
        assert!(st.state_line().contains("rows=8"));
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The controls of the waveform views (DEC-135, drawings in docs/release/waveform-controls). Each group is written once and shown in one of two ways:
//   - the pane is one among others (`Wave::big` is false): nothing but a "..." button in the corner beside "Name"; it opens a panel with all groups;
//   - the pane is maximized (`big`): the groups in one row above the waveform (author 2026-12-31: one row, not two with names under them). Groups that
//     do not fit go behind a "..." button at the right end, where they have their names.
// The key of a tool and the name of a button are in its tooltip; the name is also what a screen reader and the scripted checks see.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grp { Run, Draw, Opts, View, Go, Signals, File, Times, Range, Pointer }

impl Grp {
    pub const ALL: [Grp; 10] = [Grp::Run, Grp::Draw, Grp::Opts, Grp::View, Grp::Go, Grp::Signals, Grp::File, Grp::Times, Grp::Range, Grp::Pointer];
    /// The groups that leave the row when it is too narrow, the first one first.
    const HIDE: [Grp; 7] = [Grp::Pointer, Grp::Range, Grp::Times, Grp::File, Grp::Signals, Grp::Go, Grp::View];
    /// Widths for the first frame; measured afterwards.
    pub const START_W: [f32; 10] = [172.0, 385.0, 300.0, 226.0, 172.0, 110.0, 121.0, 375.0, 255.0, 140.0];
}

const GAP: f32 = 3.0;
const PANEL_W: f32 = 462.0;
const LABEL_W: f32 = 54.0;

/// The state of the bar that is not part of the waveform.
#[derive(Clone)]
pub struct Bar { pub open: bool, w: [f32; 10], pub hidden: Vec<Grp>, /* height of the panel's content */ pub panel_h: f32 }
impl Default for Bar { fn default() -> Self { Bar { open: false, w: Grp::START_W, hidden: vec![], panel_h: 0.0 } } }

/// A square icon button; `arrow` adds a small arrow for a button that opens a menu. `name` is its name, `tip` the tooltip.
pub fn icon_btn(ui: &mut Ui, p: &Palette, ic: Icon, on: bool, enabled: bool, arrow: bool, name: &str, tip: &str) -> egui::Response {
    let w = if arrow { SIDE_ARROW } else { wave_glyphs::SIDE };
    let (r, resp) = ui.allocate_exact_size(vec2(w, wave_glyphs::SIDE), if enabled { Sense::click() } else { Sense::hover() });
    crate::a11y::name(&resp, name, enabled);
    let pt = ui.painter();
    let (hot, down) = (enabled && resp.hovered(), enabled && resp.is_pointer_button_down_on());
    pt.rect_filled(r, CornerRadius::same(5), if on { p.accent_soft } else if down { p.border } else if hot { p.hover } else { p.raised });
    pt.rect_stroke(r, CornerRadius::same(5), if resp.has_focus() { Stroke::new(2.0, p.accent) } else { Stroke::new(1.0, if on || hot { p.accent } else { p.border }) }, StrokeKind::Inside);
    let ink = if !enabled { p.dim.gamma_multiply(0.55) } else if on { p.accent } else { p.text };
    icons::paint(pt, pos2(r.left() + 14.0, r.center().y), 7.0, ic, ink);
    if arrow { icons::paint(pt, pos2(r.right() - 8.0, r.center().y), 4.0, Icon::ChevDown, p.dim); }
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.on_hover_text(tip)
}
const SIDE_ARROW: f32 = 38.0;

/// A read-only time in a box of a fixed width, so that the groups beside it do not move while the pointer does.
fn time_box(ui: &mut Ui, p: &Palette, label: &str, value: &str, col: Color32, w: f32, tip: &str) {
    ui.label(egui::RichText::new(label).color(p.dim).size(12.0));
    let (r, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let pt = ui.painter_at(r);
    pt.rect(r, CornerRadius::same(3), p.editor, Stroke::new(1.0, p.border), StrokeKind::Inside);
    pt.text(pos2(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, value, FontId::monospace(12.5), col);
    resp.on_hover_text(tip);
}

fn popup(resp: &egui::Response, id: egui::Id) -> egui::Popup<'_> { egui::Popup::from_toggle_button_response(resp).id(id).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside) }

impl Wave {
    fn tool_name(&self) -> (&'static str, Glyph) {
        match self.tool {
            Tool::Select => ("Select", Glyph::Icon(Icon::Arrow)), Tool::Zero => ("Force 0", Glyph::Zero), Tool::One => ("Force 1", Glyph::One), Tool::ForceX => ("Force X", Glyph::X), Tool::ForceZ => ("Force Z", Glyph::Z),
            Tool::Invert => ("Invert", Glyph::Invert), Tool::Stretch => ("Stretch", Glyph::Icon(Icon::Stretch)), Tool::Clock => ("Clock", Glyph::Clock), Tool::Count => ("Count", Glyph::Count), Tool::Value => ("Value", Glyph::Icon(Icon::Braces)),
        }
    }
    fn grp_name(&self, g: Grp) -> &'static str {
        match g { Grp::Run => "Run", Grp::Draw => "Draw", Grp::Opts => self.tool_name().0, Grp::View => "View", Grp::Go => "Go to", Grp::Signals => "Signals", Grp::File => "File", Grp::Times => "Times", Grp::Range => "Range", Grp::Pointer => "" }
    }
    pub fn has_grp(&self, g: Grp) -> bool {
        match g { Grp::Run | Grp::Draw => self.editable, Grp::Opts => self.editable && matches!(self.tool, Tool::Clock | Tool::Count | Tool::Value), _ => true }
    }
    fn wid(&self, what: &str) -> egui::Id { egui::Id::new(("wave_bar", self.title.as_str(), what)) }
    fn panel_title(&self) -> String { format!("{} controls", self.title) }

    /// Zoom about the centre of the view (S19: up to the view's limit).
    fn zoom_step(&mut self, closer: bool) {
        let (lo, hi) = self.visible_range();
        let mid = (lo + hi) * 0.5;
        self.px_per_ns = if closer { (self.px_per_ns * 1.5).min(self.max_zoom()) } else { (self.px_per_ns / 1.5).max(ZOOM_MIN) };
        self.pending_x = Some((mid * self.px_per_ns - self.view_w * 0.5).max(0.0));
    }

    /// The controls of the maximized pane: the groups in one row.
    pub(super) fn bar_big(&mut self, ui: &mut Ui, p: &Palette, reqs: &mut Vec<Req>) {
        egui::Frame::new().fill(p.raised).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 4 }).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let shown: Vec<Grp> = Grp::ALL.into_iter().filter(|g| self.has_grp(*g)).collect();
            self.bar.hidden = Self::groups_to_hide(&shown, &self.bar.w, ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                for (k, g) in shown.iter().copied().filter(|g| !self.bar.hidden.contains(g)).collect::<Vec<_>>().into_iter().enumerate() {
                    if k > 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(9.0, wave_glyphs::SIDE), Sense::hover());
                        ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, p.border));
                    }
                    let r = ui.horizontal(|ui| { ui.set_min_height(wave_glyphs::SIDE); for line in 0..2 { self.grp(ui, p, reqs, g, line); } }).response.rect;
                    self.bar.w[g as usize] = r.width();
                }
                if self.bar.hidden.is_empty() { self.bar.open = false; }
                else {
                    let b = icon_btn(ui, p, Icon::More, self.bar.open, true, false, "More waveform controls", "The groups that do not fit in this window");
                    if b.clicked() { self.bar.open = !self.bar.open; }
                    let gs = self.bar.hidden.clone();
                    self.bar_panel(ui, p, reqs, &gs, b.rect);
                }
            });
            // what is wrong with a typed range, in a line of its own only while there is something to say
            if !self.range_err.is_empty() && !self.bar.hidden.contains(&Grp::Range) { ui.label(egui::RichText::new(&self.range_err).color(p.err).small()); }
        });
        ui.painter().hline(ui.min_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, p.border));
    }

    /// Which groups leave a row of `avail` points: none when all fit, else as few as possible, in the order of `Grp::HIDE`, with room for the "..." button.
    pub fn groups_to_hide(shown: &[Grp], w: &[f32; 10], avail: f32) -> Vec<Grp> {
        let need = |out: &[Grp]| -> f32 {
            let v: Vec<f32> = shown.iter().filter(|g| !out.contains(g)).map(|g| w[*g as usize]).collect();
            v.iter().sum::<f32>() + (v.len().max(1) - 1) as f32 * (9.0 + 2.0 * GAP) + if out.is_empty() { 0.0 } else { wave_glyphs::SIDE + GAP }
        };
        let mut out = vec![];
        for g in Grp::HIDE { if need(&out) <= avail { break; } if shown.contains(&g) { out.push(g); } }
        // a wide group that left may have made room for a smaller one that left before it
        for g in out.clone().into_iter().rev() { let less: Vec<Grp> = out.iter().copied().filter(|x| *x != g).collect(); if need(&less) <= avail { out = less; } }
        out
    }

    /// The controls of a pane among others: the "..." button in the corner and, beside it, the tool in use. `at` is the top left corner of the pane.
    pub(super) fn bar_corner(&mut self, ui: &mut Ui, p: &Palette, reqs: &mut Vec<Req>, at: Pos2) {
        let r = Rect::from_min_size(at + vec2(6.0, 1.0), vec2(self.corner_w() - 6.0, wave_glyphs::SIDE));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Min)));
        c.spacing_mut().item_spacing.x = GAP;
        let b = icon_btn(&mut c, p, Icon::More, self.bar.open, true, false, "Waveform controls", "Waveform controls: draw, view, go to, signals, files, run. Maximize the pane to see them all the time.");
        if b.clicked() { self.bar.open = !self.bar.open; }
        if self.shows_tool() {
            let (n, g) = self.tool_name();
            if glyph_button(&mut c, p, g, true, &format!("Tool in use: {n}. Click to go back to Select [S]")) { self.tool = Tool::Select; }
        }
        let gs: Vec<Grp> = [Grp::Draw, Grp::Opts, Grp::View, Grp::Go, Grp::Signals, Grp::File, Grp::Run].into_iter().filter(|g| self.has_grp(*g)).collect();
        self.bar_panel(ui, p, reqs, &gs, b.rect);
    }
    fn shows_tool(&self) -> bool { self.editable && self.tool != Tool::Select }
    /// Where the heading "Name" starts, right of the corner's buttons.
    pub(super) fn corner_w(&self) -> f32 { if self.big { 12.0 } else if self.shows_tool() { 74.0 } else { 42.0 } }

    /// The panel of the "..." button: one row per group. It stays open until the button is pressed again or Escape.
    fn bar_panel(&mut self, ui: &mut Ui, p: &Palette, reqs: &mut Vec<Req>, groups: &[Grp], btn: Rect) {
        if !self.bar.open { return; }
        let ctx = ui.ctx().clone();
        let title = self.panel_title();
        if crate::esc_top(&ctx, &title) && !egui::Popup::is_any_open(&ctx) { self.bar.open = false; return; }
        let scr = ctx.content_rect().shrink(6.0);
        let w = PANEL_W.min(scr.width() - 24.0);
        let pos = pos2(btn.left().min(scr.right() - w - 22.0).max(scr.left()), btn.bottom() + 4.0);
        egui::Window::new(&title).id(egui::Id::new(&title)).title_bar(false).resizable(false).collapsible(false).auto_sized().fixed_pos(pos).constrain_to(scr)
            .frame(egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(7)).inner_margin(egui::Margin::symmetric(10, 8)).shadow(ctx.global_style().visuals.popup_shadow))
            .show(&ctx, |ui| egui::ScrollArea::vertical().max_height((scr.height() - 24.0).max(120.0)).show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(GAP, 5.0);
                for g in groups.iter().copied() {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, wave_glyphs::SIDE), Sense::hover());
                        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, self.grp_name(g), FontId::proportional(12.5), p.dim);
                        ui.horizontal_wrapped(|ui| {
                            ui.set_min_height(wave_glyphs::SIDE);
                            self.grp(ui, p, reqs, g, 0);
                            if matches!(g, Grp::View | Grp::Go) { sep(ui, p); }
                            self.grp(ui, p, reqs, g, 1);
                        });
                    });
                }
                if !self.range_err.is_empty() && groups.contains(&Grp::Range) { ui.label(egui::RichText::new(&self.range_err).color(p.err).small()); }
                self.bar.panel_h = ui.min_rect().height();
            }));
    }

    /// The first or the second half (`line` 0 or 1) of a group.
    fn grp(&mut self, ui: &mut Ui, p: &Palette, reqs: &mut Vec<Req>, g: Grp, line: u8) {
        let dim = |ui: &mut Ui, t: &str| { ui.label(egui::RichText::new(t).color(p.dim).size(12.5)); };
        match (g, line) {
            (Grp::Run, 0) => {
                let b = egui::Button::new(egui::RichText::new("Simulate").color(Color32::WHITE).strong()).fill(p.accent).min_size(vec2(96.0, wave_glyphs::SIDE));
                if ui.add(b).on_hover_text("Generate a testbench from the input traces, run it with the bundled simulator and fill the output traces").clicked() { reqs.push(Req::Simulate); }
                if icon_btn(ui, p, Icon::Chip, false, true, false, "Simulate mapped netlist", "Simulate mapped netlist: run the testbench on the netlist after synthesis and compare").clicked() { reqs.push(Req::SimulateNetlist); }
            }
            (Grp::Run, _) => {
                let b = icon_btn(ui, p, Icon::Gear, false, true, true, "Run settings", "End time, sample step and parameters of the design");
                popup(&b, self.wid("run")).show(|ui| {
                    egui::Grid::new(self.wid("rungrid")).num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("End time"); self.end_field(ui); ui.end_row();
                        ui.label("Step").on_hover_text(STEP_TIP); self.step_field(ui); ui.end_row();
                        ui.label("DUT parameters");
                        let r = ui.add(egui::TextEdit::singleline(&mut self.dut_params).desired_width(110.0).hint_text("W=5").font(egui::TextStyle::Monospace)).on_hover_text("Parameter values for the design under test, for example W=5");
                        crate::a11y::name(&r, "DUT parameters", true); ui.end_row();
                    });
                    ui.label(egui::RichText::new(format!("{} steps", self.steps())).color(p.dim));
                });
            }
            (Grp::Draw, l) => {
                // square glyph buttons (own artwork, see wave_glyphs.rs); the key in brackets selects the tool while the pointer is over the waveform
                let tools: [(Tool, Glyph, &str); 10] = [
                    (Tool::Select, Glyph::Icon(Icon::Arrow), "Select [S]: click to place cursor A, drag to select a time range, Shift+click for cursor B"),
                    (Tool::Zero, Glyph::Zero, "Force 0 [0] over the dragged range"),
                    (Tool::One, Glyph::One, "Force 1 [1] (all ones on a bus) over the range"),
                    (Tool::ForceX, Glyph::X, "Force X [X] (unknown) over the dragged range. Drawn as a red hatched band. Inputs only: the testbench drives x."),
                    (Tool::ForceZ, Glyph::Z, "Force Z [Z] (high impedance) over the dragged range. Drawn as a dashed amber line at mid height. Inputs only: the testbench drives z."),
                    (Tool::Invert, Glyph::Invert, "Invert [I] the range (X stays X, Z becomes X)"),
                    (Tool::Stretch, Glyph::Icon(Icon::Stretch), "Stretch [T]: press on a value and drag to extend that value over the range"),
                    (Tool::Clock, Glyph::Clock, "Clock [C]: fill the dragged range with a clock; period and duty appear while the tool is on"),
                    (Tool::Count, Glyph::Count, "Count [N]: fill a bus with a counting value; start and interval appear while the tool is on"),
                    (Tool::Value, Glyph::Icon(Icon::Braces), "Value [V]: fill the range with a value; its field appears while the tool is on"),
                ];
                for (t, g, tip) in tools.iter().skip(if l == 0 { 0 } else { 6 }).take(if l == 0 { 6 } else { 4 }) { if glyph_button(ui, p, *g, self.tool == *t, tip) { self.tool = *t; } }
                if l == 1 {
                    sep(ui, p);
                    if icon_btn(ui, p, Icon::Undo, false, !self.undo.is_empty(), false, "Undo", "Undo (Ctrl+Z)").clicked() { self.do_undo(); }
                    if icon_btn(ui, p, Icon::Redo, false, !self.redo.is_empty(), false, "Redo", "Redo (Ctrl+Y)").clicked() { self.do_redo(); }
                }
            }
            (Grp::Opts, 0) => match self.tool {
                Tool::Clock => {
                    dim(ui, "Period"); let r = ui.add(egui::DragValue::new(&mut self.clk_period).range(2..=4000).speed(2).suffix(" ns")); crate::a11y::name(&r, "Clock period", true);
                    dim(ui, "Duty"); let r = ui.add(egui::DragValue::new(&mut self.clk_duty).range(10..=90).speed(1).suffix(" %")); crate::a11y::name(&r, "Clock duty", true);
                }
                Tool::Count => { dim(ui, "Start"); let r = ui.add(egui::DragValue::new(&mut self.count_start).range(0..=255)); crate::a11y::name(&r, "Count start", true); }
                _ => {
                    dim(ui, "Value"); let r = ui.add(egui::TextEdit::singleline(&mut self.value_hex).desired_width(70.0).font(egui::TextStyle::Monospace)); crate::a11y::name(&r, "Value to fill in", true);
                }
            },
            (Grp::Opts, _) => match self.tool {
                Tool::Clock => { if chip_button(ui, p, "Range and phase...") { let (a, b) = self.sel_ns(); self.clock_dlg = Some(ClockDlg { from: a, to: b, period: self.clk_period, duty: self.clk_duty, phase: 0 }); } }
                Tool::Count => { dim(ui, "Every"); let r = ui.add(egui::DragValue::new(&mut self.count_every).range(1..=4000).speed(2).suffix(" ns")); crate::a11y::name(&r, "Count every", true); }
                _ => { if chip_button(ui, p, "Range...") { let (a, b) = self.sel_ns(); self.value_dlg = Some(ValueDlg { from: a, to: b, text: self.value_hex.clone() }); } }
            },
            (Grp::View, 0) => {
                if icon_btn(ui, p, Icon::ZoomIn, false, true, false, "Zoom in", "Zoom in (Ctrl + mouse wheel)").clicked() { self.zoom_step(true); }
                if icon_btn(ui, p, Icon::ZoomOut, false, true, false, "Zoom out", "Zoom out (Ctrl + mouse wheel)").clicked() { self.zoom_step(false); }
                if icon_btn(ui, p, Icon::Fit, false, true, false, "Zoom to fit", "Zoom to fit the whole time range in the view").clicked() { self.fit(); }
                let sel = self.sel_t.filter(|(a, b)| b > a);
                if icon_btn(ui, p, Icon::ZoomSel, false, sel.is_some(), false, "Zoom to selection", "Zoom to selection: drag over the waveform with Select first").clicked() { if let Some((a, b)) = sel { self.zoom_to(a, b); } }
            }
            (Grp::View, _) => {
                let shown = self.show_a || self.show_b;
                let resp = glyph_resp(ui, p, Glyph::Cursors, shown, if shown { "Cursors [K]: hide the cursors A and B (their positions are kept). Right-click for only A, only B, or to remove B. Shift+click in the waveform places cursor B." } else { "Cursors [K]: show the cursors A and B. Right-click to show only A or only B." });
                if resp.clicked() { self.toggle_cursors(2); }
                resp.context_menu(|ui| {
                    ui.checkbox(&mut self.show_a, "Cursor A");
                    ui.checkbox(&mut self.show_b, "Cursor B");
                    if ui.add_enabled(self.cur_b.is_some(), egui::Button::new("Remove cursor B")).clicked() { self.cur_b = None; self.show_b = true; ui.close(); }
                });
                let snap = self.grid.snap;
                let r = icon_btn(ui, p, Icon::Magnet, snap, true, false, "Snap", "Snap to the grid: cursors, selections (new, resized, moved) and tool ranges. Hold Alt while dragging to invert Snap for that gesture.");
                crate::a11y::selected(&r, "Snap", snap);
                if r.clicked() { self.grid.snap = !snap; }
                let b = icon_btn(ui, p, Icon::Sliders, false, true, true, "Display", "Grid lines, line style and colours of the waveform");
                egui::Popup::menu(&b).id(self.wid("disp")).show(|ui| {
                    if ui.button("Grid...").clicked() { self.grid_dlg = true; }
                    if ui.button("Style...").clicked() { self.style_dlg = true; }
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Step {} ns, end {}, {} steps", self.grid_ns, fmt_time(self.end_ns as f32), self.steps())).color(p.dim).small());
                });
            }
            (Grp::Go, 0) => {
                if icon_btn(ui, p, Icon::StepPrev, false, true, false, "Previous change", "Move cursor A to the previous change of the selected signal").clicked() { self.jump_transition(false); }
                if icon_btn(ui, p, Icon::StepNext, false, true, false, "Next change", "Move cursor A to the next change of the selected signal").clicked() { self.jump_transition(true); }
            }
            (Grp::Go, _) => {
                let b = icon_btn(ui, p, Icon::Flag, !self.markers.is_empty(), true, true, "Markers", "Markers: named times. Add one at cursor A, or go to one.");
                egui::Popup::menu(&b).id(self.wid("marks")).show(|ui| self.marker_menu(ui));
                let b = icon_btn(ui, p, Icon::Search, false, true, true, "Find", "Find a value of the selected signal");
                popup(&b, self.wid("find")).show(|ui| self.find_menu(ui, p));
                let on = self.link_cursor;
                self.link_btn(ui, p, on);
            }
            (Grp::Signals, 0) => {
                if self.has_buses() {
                    // radix of the bus of the selected row (the same choice is in the right-click menu of a bus)
                    let sig = self.sel_row.and_then(|r| self.rows().get(r).copied()).filter(|r| Self::is_data_row(*r)).map(Self::row_sig).filter(|&i| self.sigs[i].width > 1);
                    const TIP: &str = "Number format of the selected bus (also: right-click the bus name)";
                    let b = icon_btn(ui, p, Icon::Radix, false, sig.is_some(), true, "Radix", if sig.is_some() { TIP } else { "Number format: click a bus in the list first" });
                    if let Some(i) = sig { egui::Popup::menu(&b).id(self.wid("radix")).show(|ui| self.radix_items(ui, i)); }
                }
            }
            (Grp::Signals, _) => {
                if self.has_buses() {
                    let all = self.sigs.iter().filter(|s| s.width > 1).all(|s| s.expanded);
                    if icon_btn(ui, p, Icon::Tree, all, true, false, if all { "Collapse all" } else { "Expand all" }, if all { "Collapse all buses: one row per bus" } else { "Expand all buses: one row per bit" }).clicked() { self.set_all_expanded(!all); }
                }
                let b = icon_btn(ui, p, Icon::AddRow, false, true, true, "Add signals", "Add rows: ports of the top module, an expression, signals inside the design");
                egui::Popup::menu(&b).id(self.wid("add")).show(|ui| {
                    if self.editable && ui.button("Ports from top").on_hover_text("One row for each port of the top module").clicked() { reqs.push(Req::Ports); }
                    if ui.button("Expression...").on_hover_text("A row computed from signals: a & ~b, count == 5").clicked() { let sel = self.selected_name().unwrap_or_default(); self.expr_dlg = Some((None, String::new(), sel, String::new())); }
                    if ui.add_enabled(self.vcd_src.is_some(), egui::Button::new("Hierarchy...")).on_hover_text("The signals inside the design").on_disabled_hover_text("The signals inside the design: after a simulation or Open VCD").clicked() { self.hier_open = true; }
                });
            }
            (Grp::File, 0) => {
                if icon_btn(ui, p, Icon::Folder, false, true, false, "Open VCD...", "Open VCD: show a waveform file").clicked() { reqs.push(Req::OpenVcd); }
                if icon_btn(ui, p, Icon::Save, false, true, false, "Save VCD...", "Save VCD: write the traces to a file").clicked() { reqs.push(Req::SaveVcd); }
            }
            (Grp::File, _) => {
                match self.cmp_label.clone() {
                    None => { if icon_btn(ui, p, Icon::Compare, false, true, false, "Compare with VCD...", "Compare with VCD: show another waveform file beside this one and mark the differences").clicked() { reqs.push(Req::CompareVcd); } }
                    Some(l) => {
                        let b = icon_btn(ui, p, Icon::Compare, true, true, false, "Comparison", &format!("Compared with {l}"));
                        egui::Popup::menu(&b).id(self.wid("cmp")).show(|ui| {
                            ui.label(egui::RichText::new(format!("compared with {l}")).color(p.dim).small());
                            if ui.button("Clear comparison").clicked() { self.clear_compare(); }
                            if ui.button("Compare with VCD...").clicked() { reqs.push(Req::CompareVcd); }
                        });
                    }
                }
                if icon_btn(ui, p, Icon::Camera, self.export_dlg, true, false, "Export image", "Export image: copy to the clipboard, save as PNG or SVG").clicked() { self.export_dlg = !self.export_dlg; }
            }
            (Grp::Times, 0) => {
                let f = |t: Option<f32>| t.map_or("-".to_string(), fmt_time);
                time_box(ui, p, "A", &f(self.va()), p.cursor, 88.0, "Cursor A, the master time bar: click in the waveform to place it");
                time_box(ui, p, "B", &f(self.vb()), p.cursor_b, 88.0, "Cursor B: right-click or Shift+click in the waveform to place it");
                let ab = self.va().zip(self.vb()).map(|(a, b)| (b - a).abs());
                let (d, tip) = match self.sel_t { Some((a, b)) => (Some(b - a), "Length of the selection"), None => (ab, "Time between the cursors A and B") };
                let hz = if self.sel_t.is_none() { d.filter(|d| *d > 0.0).map_or(String::new(), |d| format!(" ({:.3} MHz)", 1000.0 / d)) } else { String::new() };
                time_box(ui, p, "\u{394}", &(f(d) + &hz), p.text, 152.0, tip);
            }
            (Grp::Range, 0) => self.range_fields(ui, p),
            (Grp::Pointer, 0) => {
                time_box(ui, p, "Pointer", &self.hover.map_or("-".to_string(), fmt_time), p.text, 88.0, "The time under the pointer");
            }
            (Grp::Times | Grp::Range | Grp::Pointer, _) => {}
        }
    }

    fn link_btn(&mut self, ui: &mut Ui, p: &Palette, on: bool) {
        let r = icon_btn(ui, p, Icon::Link, on, true, false, "Link", "Link cursor A with the other waveform views that have Link on (Waveform, Simulation, netlist compare): moving it in one moves it in the others");
        crate::a11y::selected(&r, "Link", on);
        if r.clicked() { self.link_cursor = !on; }
    }
    fn end_field(&mut self, ui: &mut Ui) {
        let mut e = self.end_ns;
        let r = ui.add(egui::DragValue::new(&mut e).range(100..=20000).speed(10).suffix(" ns"));
        crate::a11y::name(&r, "End time", true);
        if r.changed() { let g = self.grid_ns; self.resample(e / g * g, g); }
    }
    fn step_field(&mut self, ui: &mut Ui) {
        let mut g = self.grid_ns;
        let r = ui.add(egui::DragValue::new(&mut g).range(1..=200).speed(1).suffix(" ns")).on_hover_text(STEP_TIP);
        crate::a11y::name(&r, "Step", true);
        if r.changed() { let e = self.end_ns; self.resample(e, g); }
    }
    fn radix_items(&mut self, ui: &mut Ui, i: usize) {
        for rx in Radix::ALL { if ui.selectable_label(self.sigs[i].radix == rx, rx.name()).clicked() { self.sigs[i].radix = rx; } }
        if self.enum_tabs.contains_key(&self.sigs[i].name) && ui.selectable_label(self.sigs[i].radix == Radix::Enum, Radix::Enum.name()).clicked() { self.sigs[i].radix = Radix::Enum; }
    }
    fn marker_menu(&mut self, ui: &mut Ui) {
        if ui.button("+ Marker").on_hover_text("A marker at cursor A").clicked() { let t = self.cur_a.unwrap_or(0.0); let n = self.add_marker(t, ""); self.find_note = format!("marker {n} at {}", fmt_time(t)); }
        if self.markers.is_empty() { return; }
        ui.separator();
        let (mut go, mut del) = (None, None);
        for (i, m) in self.markers.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.button(format!("{}  {}", m.text, fmt_time(m.t_ns))).on_hover_text("Move cursor A to this marker").clicked() { go = Some(i); }
                if ui.small_button("x").on_hover_text("Remove this marker").clicked() { del = Some(i); }
            });
        }
        ui.separator();
        if ui.button("Remove all markers").clicked() { self.markers.clear(); return; }
        if let Some(i) = go { self.goto_marker(i); }
        if let Some(i) = del { self.markers.remove(i); }
    }
    fn find_menu(&mut self, ui: &mut Ui, p: &Palette) {
        let id = self.wid("find_txt");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let r = ui.add(egui::TextEdit::singleline(&mut self.find_txt).id(id).desired_width(100.0).hint_text("value").font(egui::TextStyle::Monospace))
                .on_hover_text("Find: a value of the selected signal, in its radix (or x, z, 8'h1F, 0x1F, an enum name). Enter or the arrows move cursor A to the next or previous time it takes that value.");
            crate::a11y::name(&r, "Find value", true);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let back = step_button(ui, p, true, "Find the previous time the selected signal takes this value");
            let fwd = step_button(ui, p, false, "Find the next time the selected signal takes this value") || enter;
            if back || fwd {
                let txt = self.find_txt.clone();
                self.find_note = match self.find_value(&txt, fwd) { Ok(t) => format!("found at {}", fmt_time(t)), Err(e) => e };
                if enter { r.request_focus(); }
            }
        });
        let who = self.selected_name().map_or("Click a signal in the list first.".to_string(), |n| format!("in {n}"));
        ui.label(egui::RichText::new(if self.find_note.is_empty() { &who } else { &self.find_note }).color(p.dim).small());
    }
    /// S26: the start and end of the view can be typed in: Enter (or leaving the field) selects that range and shows it across the view. Without a
    /// selection and a cursor pair they show the visible range.
    fn range_fields(&mut self, ui: &mut Ui, p: &Palette) {
        let (st, en) = match self.sel_t { Some((a, b)) => (Some(a), Some(b)), None => match (self.va(), self.vb()) { (Some(a), Some(b)) => (Some(a.min(b)), Some(a.max(b))), _ => (None, None) } };
        let (vlo, vhi) = self.visible_range();
        let shown = [fmt_time(st.unwrap_or(vlo)), fmt_time(en.unwrap_or(vhi))];
        let mut commit = false;
        for (k, (label, name)) in [("From", "Start"), ("to", "End")].iter().enumerate() {
            ui.label(egui::RichText::new(*label).color(p.dim).size(12.0));
            let id = egui::Id::new(("wave_range", self.title.as_str(), k));
            if !ui.memory(|m| m.has_focus(id)) { self.range_txt[k] = shown[k].clone(); }
            let r = ui.add(egui::TextEdit::singleline(&mut self.range_txt[k]).id(id).desired_width(100.0).font(egui::TextStyle::Monospace))
                .on_hover_text(format!("{name} of the selection (else of the cursors, else of the view). Type a time (20, 20 ns, 1.5 us) and press Enter to show that range; Esc leaves it unchanged."));
            crate::a11y::name(&r, name, true);
            if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.range_txt[k].trim() != shown[k].trim() { commit = true; }
        }
        if commit {
            match check_range(&self.range_txt[0], &self.range_txt[1], self.end_ns as f32) {
                Ok((a, b)) => { self.sel_t = Some((a, b)); self.zoom_to(a, b); self.range_err.clear(); }
                Err(e) => self.range_err = e,
            }
        }
    }
}
const STEP_TIP: &str = "Sample step: the resolution of the drawn data (each step holds one value). Display > Grid... sets the grid lines and snapping.";

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Messages panel (spec 4.2, GB-M1): severity chips with counts (click shows or hides a severity, double-click shows only that severity),
// text filter, rows with id / tool / text / file:line / time, selection with click and Up/Down (jumps to file:line), suppression by id and key
// (stored in similera.proj as `suppress=`). The filtering itself is `similera_core::messages::Filter` (tested there); this file only draws it.
use crate::icons::{self, Icon};
use crate::theme::Palette;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui};
use similera_core::explain;
use similera_core::messages::{Filter, Msg, Sev, SevRule};

pub struct MsgView {
    /// `(id, key)` of the message shown in the Explain window (GS-2); drawn by `explain_window`
    pub explain: Option<(String, String)>,
    /// frame in which the Explain window was opened (a click outside does not close it in that frame)
    pub explain_frame: u64,
    pub f: Filter,
    /// index into the message list of the selected row
    pub sel: Option<usize>,
    /// the Messages panel owns Up/Down (set by a click on a row, cleared by a click elsewhere)
    pub focus: bool,
    /// panel area of the last frame (to decide where a click went)
    pub rect: Rect,
    pub win_suppressed: bool,
    /// G-16: severity rules of the project (severity= in similera.proj), applied to the message list by main.rs every frame
    pub rules: Vec<SevRule>,
    /// G-16: text fields of the Suppressed window (a pattern to hide; a rule pattern and its severity)
    pub hide_edit: String,
    pub rule_edit: String,
    pub rule_sev: Sev,
    /// a row to bring into view on the next frame
    pub scroll_to: Option<usize>,
    snap: [bool; 4],
}

impl Default for MsgView {
    fn default() -> Self { MsgView { explain: None, explain_frame: 0, f: Filter::default(), sel: None, focus: false, rect: Rect::NOTHING, win_suppressed: false, rules: vec![], hide_edit: String::new(), rule_edit: String::new(), rule_sev: Sev::Error, scroll_to: None, snap: [true; 4] } }
}

#[derive(Default)]
pub struct Out {
    pub jump: Option<(String, usize)>,
    /// `ID/key` to add to the suppression list
    pub suppress: Option<String>,
    /// index of a message whose Build Log line should be shown (double-click or the context menu; needs `log_ref`)
    pub show_log: Option<usize>,
    /// G-16: a severity rule to add (the row's context menu)
    pub rule: Option<SevRule>,
}

pub fn color(p: &Palette, s: Sev) -> Color32 {
    match s { Sev::Error => p.err, Sev::Important => p.err.lerp_to_gamma(p.warn, 0.45), Sev::Warning => p.warn, Sev::Info => p.info }
}

fn icon_of(s: Sev) -> Icon { match s { Sev::Error => Icon::Error, Sev::Important | Sev::Warning => Icon::Warn, Sev::Info => Icon::Info } }

fn chip_label(s: Sev) -> &'static str { match s { Sev::Error => "Errors", Sev::Important => "Important", Sev::Warning => "Warnings", Sev::Info => "Info" } }

/// Chips, text filter and the Suppressed button (the header row of the Messages tab).
pub fn header(ui: &mut Ui, p: &Palette, mv: &mut MsgView, msgs: &[Msg]) {
    let counts = mv.f.counts(msgs);
    for sev in Sev::ALL {
        let k = sev.rank();
        let on = mv.f.show[k];
        let text = format!("{}  {}", chip_label(sev), counts[k]);
        let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.0), p.text);
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 34.0, 24.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{}: click shows or hides, double-click shows only this severity (again: all)", sev.label()));
        crate::a11y::name(&resp, &text, true);
        let c = color(p, sev);
        ui.painter().rect_filled(r, CornerRadius::same(12), if on { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 36) } else { Color32::TRANSPARENT });
        ui.painter().rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, if on { c } else { p.border }), egui::StrokeKind::Inside);
        icons::paint(ui.painter(), pos2(r.left() + 13.0, r.center().y), 4.5, icon_of(sev), if on { c } else { p.dim });
        ui.painter().text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(13.0), if on { p.text } else { p.dim });
        if resp.double_clicked() { mv.f.show = mv.snap; mv.f.isolate(sev); }
        else if resp.clicked() { mv.snap = mv.f.show; mv.f.show[k] = !on; }
    }
    // GS-4: the Lint source chip appears once a lint run has put findings into the panel; it shows only those rows (click again: all)
    if msgs.iter().any(|m| m.tool == "lint") {
        ui.add_space(4.0);
        let n = msgs.iter().filter(|m| m.tool == "lint" && m.id != "LNT-000" && !mv.f.is_suppressed(m)).count();
        let on = mv.f.only_tool.as_deref() == Some("lint");
        let text = format!("Lint  {n}");
        let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.0), p.text);
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 24.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show only the findings of the lint check (click again: all messages). The last lint row lists what was not checked.");
        crate::a11y::name(&resp, &text, true);
        ui.painter().rect_filled(r, CornerRadius::same(12), if on { p.accent_soft } else { Color32::TRANSPARENT });
        ui.painter().rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, if on { p.accent } else { p.border }), egui::StrokeKind::Inside);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), if on { p.text } else { p.dim });
        if resp.clicked() { mv.f.only_tool = if on { None } else { Some("lint".into()) }; }
    } else if mv.f.only_tool.is_some() { mv.f.only_tool = None; }
    ui.add_space(6.0);
    let te = egui::TextEdit::singleline(&mut mv.f.text).hint_text("Filter messages").desired_width(120.0).font(FontId::proportional(13.0));
    let resp = ui.add(te).on_hover_text("Substring of the text, the id, the tool or the file name");
    if resp.gained_focus() { mv.focus = false; }
    let n = mv.f.suppressed_count(msgs);
    if !mv.f.suppressed.is_empty() || !mv.rules.is_empty() {
        let label = if mv.f.suppressed.is_empty() { format!("Rules  {}", mv.rules.len()) } else { format!("Hidden  {n}") };
        if crate::wave::chip_button(ui, p, &label) { mv.win_suppressed = true; }
    }
}

/// R3: the result of the last step in one coloured line above the messages, with the button for the next one. True: the button was clicked.
/// `good`: passed (green), failed (red) or neither.
pub fn result(ui: &mut Ui, p: &Palette, good: Option<bool>, text: &str, next: Option<&str>) -> bool {
    let c = match good { Some(true) => p.ok, Some(false) => p.err, None => p.warn };
    let mut hit = false;
    egui::Frame::new().fill(Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 36)).inner_margin(egui::Margin::symmetric(10, 3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 22.0), Sense::hover());
            icons::paint(ui.painter(), r.center(), 5.5, match good { Some(true) => Icon::Check, Some(false) => Icon::Close, None => Icon::Info }, c);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(n) = next { hit = ui.button(RichText::new(n).color(p.text)).clicked(); }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.add(egui::Label::new(RichText::new(text).size(14.0).color(p.text)).truncate()); });
            });
        });
    });
    hit
}

/// The status notes of the program itself (no finding of a tool): their code says nothing to a reader, so the rows leave it out.
fn plain(m: &Msg) -> bool { m.id == "FLW-000" }

/// The message rows. Returns what the user asked for (jump, suppress).
pub fn list(ui: &mut Ui, p: &Palette, mv: &mut MsgView, msgs: &[Msg], rel: &str) -> Out {
    let mut out = Out::default();
    let rows = mv.f.visible(msgs);
    mv.rect = ui.max_rect();
    let scroll_to = mv.scroll_to.take();
    let stick = mv.sel.is_none() && mv.f.text.is_empty();
    egui::ScrollArea::vertical().id_salt("msgs").auto_shrink([false, false]).stick_to_bottom(stick).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (k, &i) in rows.iter().enumerate() {
            let m = &msgs[i];
            // a long text continues on the next lines (at most four); the full text is in the tooltip and in Copy message
            let mono = |t: &str, s: f32| ui.painter().layout_no_wrap(t.to_string(), crate::fonts::mono(s), Color32::WHITE).size().x;
            let place = m.loc.as_ref().map(|(f, l)| format!("{f}:{l}"));
            let tag = format!("[{}]", m.tool);
            let x_text = if plain(m) { 32.0 } else { 32.0 + mono(&m.id, 12.0).max(62.0) + 6.0 + mono(&tag, 13.0) + 8.0 };
            let x_end = 96.0 + place.as_ref().map_or(0.0, |t| mono(t, 12.0) + 8.0);
            let text = if rel.is_empty() { m.text.clone() } else { m.text.replace(rel, "") };
            let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(14.0), p.text, (ui.available_width() - x_text - x_end).max(60.0));
            job.wrap.max_rows = 4;
            let tg = ui.painter().layout_job(job);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), (tg.size().y + 7.0).max(24.0)), Sense::click());
            let y = r.top() + 12.0;
            crate::a11y::lazy(&resp, true, || format!("{} {}: {}", m.sev.label(), m.id, m.text));
            let resp = if m.loc.is_some() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
            let selected = mv.sel == Some(i);
            if k % 2 == 1 { ui.painter().rect_filled(r, CornerRadius::ZERO, p.hover.gamma_multiply(0.5)); }
            if selected { ui.painter().rect_filled(r, CornerRadius::ZERO, p.accent_soft); }
            else if resp.hovered() && m.loc.is_some() { ui.painter().rect_filled(r, CornerRadius::ZERO, p.accent_soft.gamma_multiply(0.6)); }
            if selected { ui.painter().rect_filled(Rect::from_min_max(r.left_top(), pos2(r.left() + 3.0, r.bottom())), CornerRadius::ZERO, p.accent); }
            if scroll_to == Some(i) { ui.scroll_to_rect(r, None); }
            let c = color(p, m.sev);
            // GS-2: the small info button between the file:line and the time opens the Explain window
            let has_ex = explain::explain_msg(m).is_some();
            let mut info_clicked = false;
            if has_ex {
                let ipos = pos2(r.right() - 82.0, y);
                let ir = Rect::from_center_size(ipos, vec2(20.0, 20.0));
                let iresp = ui.interact(ir, ui.make_persistent_id(("explain-info", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Explain this message");
                crate::a11y::name(&iresp, "Explain this message", true);
                let col = if iresp.hovered() { p.accent } else { p.dim };
                ui.painter().circle_stroke(ipos, 7.0, Stroke::new(1.2, col));
                ui.painter().text(ipos, Align2::CENTER_CENTER, "i", FontId::proportional(11.0), col);
                if iresp.clicked() { info_clicked = true; mv.sel = Some(i); mv.explain = Some((m.id.clone(), m.key.clone())); mv.explain_frame = ui.ctx().cumulative_frame_nr(); }
            }
            icons::paint(ui.painter(), pos2(r.left() + 16.0, y), 5.0, icon_of(m.sev), c);
            if !plain(m) {
                let id = ui.painter().text(pos2(r.left() + 32.0, y), Align2::LEFT_CENTER, &m.id, crate::fonts::mono(12.0), p.dim);
                ui.painter().text(pos2(id.right().max(r.left() + 32.0 + 62.0) + 6.0, y), Align2::LEFT_CENTER, &tag, crate::fonts::mono(13.0), crate::tool_color(p, &m.tool));
            }
            if let Some(t) = place { ui.painter().text(pos2(r.right() - 96.0, y), Align2::RIGHT_CENTER, t, crate::fonts::mono(12.0), p.accent); }
            let cut = tg.elided;
            ui.painter().galley(pos2(r.left() + x_text, r.top() + 3.5), tg, p.text);
            ui.painter().text(pos2(r.right() - 12.0, y), Align2::RIGHT_CENTER, &m.t, crate::fonts::mono(12.0), p.dim);
            let resp = match (&m.loc, cut) { (Some(_), false) => resp.on_hover_text("Open the file at this line"), (_, true) => resp.on_hover_text(&m.text), _ => resp };
            if resp.clicked() && !info_clicked {
                mv.sel = Some(i); mv.focus = true;
                if let Some(l) = &m.loc { out.jump = Some(l.clone()); }
            }
            if resp.double_clicked() && m.log_ref.is_some() { out.show_log = Some(i); }
            resp.context_menu(|ui| {
                if has_ex && ui.button("Explain this message").clicked() { mv.sel = Some(i); mv.explain = Some((m.id.clone(), m.key.clone())); mv.explain_frame = ui.ctx().cumulative_frame_nr(); ui.close(); }
                if m.log_ref.is_some() && ui.button("Show in Build Log").clicked() { out.show_log = Some(i); ui.close(); }
                if ui.button(format!("Suppress {} ({})", m.id, m.key)).clicked() { out.suppress = Some(m.suppress_key()); ui.close(); }
                ui.menu_button(format!("Treat {} ({}) as", m.id, m.key), |ui| {
                    for s in Sev::ALL {
                        if s == m.sev { continue; }
                        if ui.button(s.label()).clicked() { out.rule = Some(SevRule { pattern: m.suppress_key(), sev: s }); ui.close(); }
                    }
                });
                if ui.button("Message Rules...").clicked() { mv.win_suppressed = true; ui.close(); }
                if ui.button("Copy message").clicked() { crate::export::copy_text(ui.ctx(), format!("{} [{}] {}", m.id, m.tool, m.text)); ui.close(); }
                if let Some((f, l)) = &m.loc { if ui.button(format!("Go to {f}:{l}")).clicked() { out.jump = Some((f.clone(), *l)); mv.sel = Some(i); ui.close(); } }
            });
            // GS-3: the hint of the selected message sits on its own line under the row
            if selected {
                if let Some(h) = explain::hint_of(m) {
                    let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                    ui.painter().rect_filled(hr, CornerRadius::ZERO, p.accent_soft.gamma_multiply(0.5));
                    ui.painter().with_clip_rect(hr.shrink2(vec2(32.0, 0.0))).text(pos2(hr.left() + 32.0, hr.center().y), Align2::LEFT_CENTER, format!("Hint: {h}"), FontId::proportional(13.0), p.text);
                }
            }
        }
        if rows.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let why = if msgs.is_empty() { "No messages yet. Run a step from the Flow Navigator." } else { "No message matches the filter." };
            ui.painter().text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, why, FontId::proportional(13.5), p.dim);
        }
    });
    out
}

/// Up/Down while the panel owns the keyboard: moves the selection over the visible rows; returns the jump for a row with a location.
/// Call before the dock is drawn, so that the editor does not see the arrow keys first.
pub fn keys(ctx: &egui::Context, mv: &mut MsgView, msgs: &[Msg]) -> Option<(String, usize)> {
    if !mv.focus || ctx.egui_wants_keyboard_input() { return None; }
    let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
    let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
    if !down && !up { return None; }
    let rows = mv.f.visible(msgs);
    if rows.is_empty() { return None; }
    let at = mv.sel.and_then(|s| rows.iter().position(|r| *r == s));
    let next = match (at, down) {
        (None, true) => 0,
        (None, false) => rows.len() - 1,
        (Some(a), true) => (a + 1).min(rows.len() - 1),
        (Some(a), false) => a.saturating_sub(1),
    };
    mv.sel = Some(rows[next]);
    mv.scroll_to = mv.sel;
    ctx.request_repaint();
    msgs[rows[next]].loc.clone()
}

/// The Explain window (GS-2): title, what it means, why it happens, how to fix it, an example and links to related messages, from
/// `similera_core::explain`. Bounded to the app window, scrollable; closes with Esc, with the title-bar button, or with a click outside.
pub fn explain_window(ctx: &egui::Context, p: &Palette, mv: &mut MsgView) {
    let Some((id, key)) = mv.explain.clone() else { return };
    let Some(e) = explain::explain_all(&format!("{id}/{key}")).into_iter().next().or_else(|| explain::explain(&id)) else { mv.explain = None; return };
    let title = "Explain message";
    // (Esc is handled below with the window's own layer id: `crate::esc_top` rebuilds the id from the title, which does not match the
    // id egui 0.38 gives a window, see the test `esc_top_formula_does_not_match_the_window_layer`)
    let mut open = true;
    let mut goto: Option<(String, String)> = None;
    let max_h = (ctx.content_rect().height() - 24.0).max(160.0);
    let shown = egui::Window::new(title).open(&mut open).collapsible(false).resizable(true).default_width(560.0f32.min(crate::web::fit_w(ctx))).max_width(crate::web::fit_w(ctx)).max_height(max_h)
        .constrain_to(ctx.content_rect().shrink(8.0)).vscroll(true).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&e.id).monospace().color(p.accent).size(14.0));
                ui.label(RichText::new(&e.key).monospace().color(p.dim).size(13.0));
            });
            ui.label(RichText::new(&e.title).strong().size(17.0).color(p.text));
            ui.add_space(6.0);
            let section = |ui: &mut Ui, head: &str, body: &str| {
                ui.add_space(4.0);
                ui.label(RichText::new(head).strong().color(p.accent).size(13.5));
                ui.add(egui::Label::new(RichText::new(body).size(14.0).color(p.text)).wrap());
            };
            section(ui, "What it means", &e.what);
            section(ui, "Why it happens", &e.why);
            section(ui, "How to fix it", &e.fix);
            if !e.example.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new("Example").strong().color(p.accent).size(13.5));
                egui::Frame::new().fill(p.hover.gamma_multiply(0.6)).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&e.example).monospace().size(13.0).color(p.text)).wrap());
                });
            }
            if !e.see.is_empty() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("See also:").color(p.dim));
                    for s in &e.see {
                        if ui.link(RichText::new(s).monospace().color(p.accent)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if let Some(t) = explain::explain(s) { goto = Some((t.id.clone(), t.key.clone())); }
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy").on_hover_text("Copy the explanation as text").clicked() { crate::export::copy_text(ui.ctx(), explain::render(e)); }
                if ui.button("Close").clicked() { goto = Some((String::new(), String::new())); }
            });
        });
    // Esc closes it when it is the top window; a click outside closes it (not in the frame that opened it)
    if let Some(r) = shown {
        let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id);
        if top && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { open = false; }
        let rect = r.response.rect;
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().map_or(false, |pp| !rect.contains(pp)));
        if outside && ctx.cumulative_frame_nr() > mv.explain_frame + 1 { open = false; }
    }
    match goto {
        Some((a, _)) if a.is_empty() => mv.explain = None,
        Some(t) => { mv.explain = Some(t); mv.explain_frame = ctx.cumulative_frame_nr(); }
        None => {}
    }
    if !open { mv.explain = None; }
}

/// What the Suppressed window asks for (G-16 added patterns and severity rules).
#[derive(Default)]
pub struct WinOut {
    /// an entry of the suppression list to remove
    pub restore: Option<String>,
    /// an entry (an `ID/key`, an id or a pattern with `*`) to add to the suppression list
    pub hide: Option<String>,
    /// the new list of severity rules, when it changed
    pub rules: Option<Vec<SevRule>>,
}

/// The list of suppressed ids with a button to bring each back, a field to hide by pattern, and the severity rules (G-16).
/// (Also draws the Explain window, so that `main.rs` needs no extra call: this function is already called once per frame.)
pub fn suppressed_window(ctx: &egui::Context, p: &Palette, mv: &mut MsgView, msgs: &[Msg]) -> WinOut {
    explain_window(ctx, p, mv);
    let mut out = WinOut::default();
    if !mv.win_suppressed { return out; }
    let mut open = true; // Esc: handled below with the window's own layer id (`crate::esc_top` does not match the window in egui 0.38)
    let mut keys: Vec<String> = mv.f.suppressed.iter().cloned().collect();
    keys.sort();
    let mut rules = mv.rules.clone();
    let mut rules_changed = false;
    let shown = egui::Window::new("Suppressed messages").open(&mut open).collapsible(false).vscroll(true).max_height((ctx.content_rect().height() - 24.0).max(120.0)).constrain_to(ctx.content_rect().shrink(8.0)).resizable(true).default_width(460.0).show(ctx, |ui| {
        ui.label(RichText::new("Hidden messages").strong().color(p.accent));
        if keys.is_empty() { ui.label("Nothing is suppressed."); }
        for k in &keys {
            let n = Filter::entry_count(k, msgs);
            ui.horizontal(|ui| {
                ui.monospace(k);
                ui.colored_label(p.dim, format!("{n} message(s) hidden"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if ui.button("Restore").clicked() { out.restore = Some(k.clone()); } });
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut mv.hide_edit).hint_text("LNT-010, LNT-01*, */slang-warning").desired_width(220.0))
                .on_hover_text("An id (all its messages), ID/key, or a pattern where * stands for any text");
            let ok = !mv.hide_edit.trim().is_empty() && !mv.hide_edit.contains(',');
            if ui.add_enabled(ok, egui::Button::new("Hide")).clicked() { out.hide = Some(mv.hide_edit.trim().to_string()); mv.hide_edit.clear(); }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Severity rules").strong().color(p.accent));
        if rules.is_empty() { ui.label("No rule: every message keeps the severity its tool gave it."); }
        let mut remove = None;
        for (i, r) in rules.iter().enumerate() {
            let n = msgs.iter().filter(|m| similera_core::messages::pattern_matches(&r.pattern, &m.suppress_key())).count();
            ui.horizontal(|ui| {
                ui.monospace(&r.pattern);
                ui.label(RichText::new(format!("-> {}", r.sev.label())).color(color(p, r.sev)));
                ui.colored_label(p.dim, format!("{n} message(s)"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if ui.button("Remove").clicked() { remove = Some(i); } });
            });
        }
        if let Some(i) = remove { rules.remove(i); rules_changed = true; }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut mv.rule_edit).hint_text("LNT-010, ICV-004/tb-summary-none").desired_width(200.0))
                .on_hover_text("An id, ID/key or a pattern with *; the first rule that matches a message wins");
            egui::ComboBox::from_id_salt("rule-sev").selected_text(mv.rule_sev.label()).show_ui(ui, |ui| { for s in Sev::ALL { ui.selectable_value(&mut mv.rule_sev, s, s.label()); } });
            let ok = !mv.rule_edit.trim().is_empty() && !mv.rule_edit.contains([',', ':']);
            if ui.add_enabled(ok, egui::Button::new("Add rule")).clicked() { rules.push(SevRule { pattern: mv.rule_edit.trim().to_string(), sev: mv.rule_sev }); mv.rule_edit.clear(); rules_changed = true; }
        });
        ui.add_space(6.0);
        ui.colored_label(p.dim, "Saved in the project file (suppress= and severity=). A rule can raise any message and lower warnings and notes; an Error is never lowered. Removing a rule does not change the messages already listed: they get their tool's severity again at the next run. A suppressed message stays in the Log tab and the run folder.");
    });
    if let Some(r) = shown {
        let top = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id);
        if top && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { open = false; }
    }
    if !open { mv.win_suppressed = false; }
    if rules_changed { out.rules = Some(rules); }
    out
}
#[cfg(test)]
mod tests {
    //! The Explain button, window and Esc/click-outside closing, driven headlessly: an egui `Context` is run frame by frame with raw pointer
    //! and key events (no OS window, so no desktop input is needed). It checks the interaction logic, not how it looks.
    use super::*;
    use similera_core::messages::parse_log;

    struct Rig { ctx: egui::Context, mv: MsgView, msgs: Vec<Msg>, p: Palette, t: f64 }

    impl Rig {
        fn new() -> Rig {
            let msgs = parse_log("yosys", include_str!("../../core/tests/fixtures/logs/p4_delay.txt"));
            Rig { ctx: egui::Context::default(), mv: MsgView::default(), msgs, p: crate::theme::palette_by_id("dark"), t: 0.0 }
        }
        fn frame(&mut self, events: Vec<egui::Event>) -> Out {
            self.t += 0.05;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 400.0)));
            raw.time = Some(self.t);
            raw.focused = true; // a window without focus ignores key events
            raw.events = events;
            let mut out = Out::default();
            let (mv, msgs, p) = (&mut self.mv, &self.msgs, &self.p);
            let mut o = self.ctx.run_ui(raw, |ui| {
                out = list(ui, p, mv, msgs, "");
                explain_window(&ui.ctx().clone(), p, mv);
            });
            o.textures_delta.clear(); // never painted here: a debug build panics on dropped font texture deltas
            out
        }
        fn click(&mut self, at: egui::Pos2, button: egui::PointerButton) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![egui::Event::PointerButton { pos: at, button, pressed: true, modifiers: egui::Modifiers::NONE }]);
            self.frame(vec![egui::Event::PointerButton { pos: at, button, pressed: false, modifiers: egui::Modifiers::NONE }]);
            self.frame(vec![]);
        }
        /// the Explain window exists as a top-level area (the only Middle-order area of the rig)
        fn window_open(&self) -> bool { self.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)).is_some() }
        /// what `crate::esc_top` compares against: the layer id rebuilt from the title
        fn esc_top_layer(&self) -> bool { self.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(egui::LayerId::new(egui::Order::Middle, egui::Id::new("Explain message"))) }
    }

    /// Known issue of 2026-12-04: the painted message rows and their info buttons had no name in the accessibility tree (the audit could not find them).
    #[test]
    fn every_clickable_message_widget_has_a_name() {
        let msgs = parse_log("yosys", include_str!("../../core/tests/fixtures/logs/p4_delay.txt"));
        let p = crate::theme::palette_by_id("dark");
        let mut mv = MsgView::default();
        let out = crate::a11y::testing::run_surface(vec2(900.0, 400.0), |ui| { let _ = list(ui, &p, &mut mv, &msgs, ""); });
        let all = crate::a11y::testing::clickables(&out);
        assert!(all.len() >= msgs.len(), "the accessibility tree has {} clickable nodes for {} messages: is AccessKit on?", all.len(), msgs.len());
        let bad = crate::a11y::testing::unnamed_clickables(&out);
        assert!(bad.is_empty(), "clickable message widgets without a name: {bad:?}");
    }

    #[test]
    fn info_button_opens_the_explain_window_and_esc_closes_it() {
        let mut r = Rig::new();
        for _ in 0..3 { r.frame(vec![]); }
        let area = r.mv.rect;
        assert!(area.width() > 300.0, "list was not laid out: {area:?}");
        assert!(r.mv.explain.is_none());
        // the info button of the first row (an error row with an explanation) sits 82 px left of the row's right edge
        let rows = r.mv.f.visible(&r.msgs);
        let k = rows.iter().position(|&i| r.msgs[i].id == "YOS-007").expect("a YOS-007 row");
        let first = rows[k];
        r.click(pos2(area.right() - 82.0, area.top() + 24.0 * k as f32 + 12.0), egui::PointerButton::Primary);
        assert_eq!(r.mv.explain, Some(("YOS-007".to_string(), "timing-control".to_string())), "info button did not open the explanation");
        assert_eq!(r.mv.sel, Some(first));
        assert!(r.window_open(), "the Explain window is not shown");
        // Esc closes it
        r.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: Some(egui::Key::Escape), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        r.frame(vec![]);
        assert!(r.mv.explain.is_none(), "Esc did not close the Explain window");
    }

    #[test]
    fn click_outside_closes_but_the_opening_click_does_not() {
        let mut r = Rig::new();
        for _ in 0..3 { r.frame(vec![]); }
        r.mv.explain = Some(("YOS-007".into(), "timing-control".into()));
        r.mv.explain_frame = r.ctx.cumulative_frame_nr();
        for _ in 0..4 { r.frame(vec![]); }
        assert!(r.mv.explain.is_some() && r.window_open());
        // a press far from the window (its default width is 560 px and it opens near the top-left)
        r.click(pos2(880.0, 390.0), egui::PointerButton::Primary);
        assert!(r.mv.explain.is_none(), "a click outside did not close the window");
    }

    /// GS-4: the Lint chip only exists while lint findings are in the panel, and a source filter never outlives them (otherwise a new run
    /// without lint rows would show an empty panel with no chip to switch the filter off).
    #[test]
    fn lint_chip_exists_only_with_lint_messages_and_the_source_filter_is_reset_without_them() {
        let ctx = egui::Context::default();
        let p = crate::theme::palette_by_id("dark");
        let mut mv = MsgView::default();
        let lint = Msg { id: "LNT-003".into(), key: "width-expand".into(), sev: Sev::Warning, tool: "lint".into(), text: "w".into(), t: "".into(), loc: None, col: None, log_ref: None };
        let mut frame = |mv: &mut MsgView, msgs: &[Msg]| {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 400.0)));
            let mut o = ctx.run_ui(raw, |ui| { ui.horizontal(|ui| header(ui, &p, mv, msgs)); });
            o.textures_delta.clear();
        };
        mv.f.only_tool = Some("lint".into());
        frame(&mut mv, &[lint.clone()]);
        assert_eq!(mv.f.only_tool.as_deref(), Some("lint"), "the chip is there, the filter stays");
        frame(&mut mv, &[Msg::status(Sev::Info, "flow", "Run Synthesis started".into(), "00:00:01")]);
        assert!(mv.f.only_tool.is_none(), "no lint rows any more: the filter is reset");
    }

    #[test]
    fn unknown_message_has_no_info_button_and_no_window() {
        let mut r = Rig::new();
        r.msgs = vec![Msg::status(Sev::Info, "flow", "Run Synthesis started".into(), "00:00:01")];
        for _ in 0..3 { r.frame(vec![]); }
        let area = r.mv.rect;
        r.click(pos2(area.right() - 82.0, area.top() + 12.0), egui::PointerButton::Primary);
        // FLW-000 has an entry, so the button exists; a message with an id that has none must not open a window
        r.msgs = vec![Msg { id: "ZZZ-999".into(), key: "x".into(), ..r.msgs[0].clone() }];
        r.mv.explain = None;
        for _ in 0..3 { r.frame(vec![]); }
        r.click(pos2(area.right() - 82.0, area.top() + 12.0), egui::PointerButton::Primary);
        assert!(r.mv.explain.is_none());
        // and a stale request for an id without an entry is dropped, not shown
        r.mv.explain = Some(("ZZZ-999".into(), "x".into()));
        r.frame(vec![]);
        assert!(r.mv.explain.is_none());
    }

    /// Finding for the owner of `main.rs`: `esc_top(ctx, title)` compares the top layer with `LayerId::new(Middle, Id::new(title))`, but egui
    /// 0.38 gives a `Window` another id, so the comparison is false while the window is on top and Esc never closes the windows that rely on it
    /// (Suppressed messages, and the 11 floating windows of the audit commit). The window's own `response.layer_id` is the reliable value.
    #[test]
    fn esc_top_formula_does_not_match_the_window_layer() {
        let mut r = Rig::new();
        for _ in 0..3 { r.frame(vec![]); }
        r.mv.explain = Some(("YOS-007".into(), "timing-control".into()));
        r.mv.explain_frame = r.ctx.cumulative_frame_nr();
        for _ in 0..3 { r.frame(vec![]); }
        assert!(r.window_open());
        assert!(!r.esc_top_layer(), "if this starts to hold, esc_top works again and this test can be removed");
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Pin Assignment window (spec 4.4 GB-W2): the ports of the top module against the pins of the board, assigned by a dropdown or by name, checked
// (`PIN-001` unassigned, `PIN-002` pin used twice, `PIN-003` direction), written as the project's constraints file. The table is read from the
// constraints file, so the file stays the single source of truth; drag and drop is not implemented (dropdown only).
use crate::icons::{self, Icon};
use crate::theme::Palette;
use crate::ui_board::Probe;
use crate::wave;
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, RichText, Ui};
use similera_core::board::{self, BoardPack, PinTable};
use similera_core::messages::{Msg, Sev};
use similera_core::project::Project;
use std::path::PathBuf;

/// The window with the board's picture.
pub const PIC_TITLE: &str = "Pins on the Board";

#[derive(Default)]
pub struct State {
    table: Option<PinTable>,
    board: Option<BoardPack>,
    /// the project the table was built for (folder, top, part): rebuilt when it changes
    key: (PathBuf, String, String),
    filter: String,
    /// a fingerprint of the project's texts: the ports are read again when it changes; the pins of ports that went away while the table has
    /// unwritten changes (they come back with the port, for example while its line is being typed)
    texts: u64,
    gone: std::collections::BTreeMap<String, String>,
    pub dirty: bool,
    status: String,
    /// the pin messages last handed to the Messages panel (id and text per line)
    posted: Option<String>,
    /// S8: the row whose BOARD PIN list is open (its filter gets the keyboard when it opens) and the table's scroll offsets, held while it is open
    pick_open: Option<usize>,
    lock: (f32, f32),
    pic: crate::pin_picture::Pic,
    /// the window with the board's picture is open; its last line of text
    show_pic: bool,
    pic_line: String,
}

/// What the window asks the shell to do.
#[derive(Default)]
pub struct Out { pub toast: Option<String>, /// the constraints file was written: the shell marks the implementation stale and refreshes its editor
    pub wrote: bool,
    /// the pin checks changed: they replace the earlier `PIN-` rows of the Messages panel
    pub msgs: Option<Vec<Msg>>,
    /// S10: what Assign by name did (matched, and the ports it could not match), for the Messages panel
    pub info: Option<String> }

/// S10: the line Assign by name leaves: how many port bits it matched and which ports have no pin of the same name.
pub fn assign_summary(matched: usize, left: &[String]) -> String {
    let head = format!("Assign by name: {matched} port bit(s) matched");
    if left.is_empty() { head } else { format!("{head}; no board pin of the same name for {}: choose their pins from the list", left.join(", ")) }
}

impl State {
    fn rebuild(&mut self, p: &Project) {
        self.key = (p.dir.clone(), p.top.clone(), p.part.clone());
        self.board = BoardPack::for_part(&p.part);
        self.table = self.board.as_ref().map(|b| PinTable::from_project(p, b));
        self.dirty = false;
        self.status.clear();
        self.posted = None;
        self.gone.clear();
        self.texts = texts_key(p);
    }

    /// The top module's ports changed since the table was read (a port added in the editor): the table follows. Without unwritten changes it is
    /// read again; with some, the pins already chosen stay.
    fn follow_ports(&mut self, p: &Project) {
        let k = texts_key(p);
        if k == self.texts { return; }
        self.texts = k;
        let bits = PinTable::ports_of(p);
        let Some(t) = self.table.as_mut() else { return };
        if t.bits == bits { return; }
        if !self.dirty { self.rebuild(p); return; }
        t.bits = bits;
        let has = |n: &String| t.bits.iter().any(|b| b.name == *n);
        let left: Vec<String> = t.assign.keys().filter(|n| !has(n)).cloned().collect();
        let back: Vec<String> = self.gone.keys().filter(|n| has(n)).cloned().collect();
        for n in left { if let Some(v) = t.assign.remove(&n) { self.gone.insert(n, v); } }
        for n in back { if let Some(v) = self.gone.remove(&n) { t.assign.entry(n).or_insert(v); } }
    }
}

fn texts_key(p: &Project) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for d in &p.docs { d.text.hash(&mut h); }
    h.finish()
}

/// Whether the filter text of the pin list keeps this resource: its name or group contains the text, or its pin is the text (`J15`).
fn filter_keeps(r: &board::Resource, q: &str) -> bool { q.is_empty() || r.label.to_lowercase().contains(q) || r.group.to_lowercase().contains(q) || r.pin.to_lowercase() == q }

fn sev_col(p: &Palette, s: Sev) -> Color32 { match s { Sev::Error => p.err, Sev::Important => p.warn, Sev::Warning => p.warn, Sev::Info => p.info } }

/// The least height of a pin list's content.
const LIST_H: f32 = 220.0;

/// The Pin Assignment panel (a tab of the right-hand dock pane). It is laid out for a narrow pane: buttons wrap, and each port bit is one row
/// (name, direction, board pin picker, pin). `probe` is the selection shared with the Board pane (GS-20b): a click on a port bit selects it there.
pub fn panel(ui: &mut Ui, p: &Palette, st: &mut State, proj: &mut Project, probe: &mut Probe) -> Out {
    let mut out = None;
    probe.pins_dirty = st.dirty;
    // a narrow pane scrolls sideways instead of clipping the table
    // S8: while a BOARD PIN list is open the panel does not move under it (the list stays where it opened)
    let mut sa = egui::ScrollArea::horizontal().id_salt("pins_h").auto_shrink([false, false]);
    if st.pick_open.is_some() { sa = sa.horizontal_scroll_offset(st.lock.0); }
    let o = sa.show(ui, |ui| { ui.set_min_width(340.0); out = Some(panel_inner(ui, p, st, proj, probe)); });
    if st.pick_open.is_none() { st.lock.0 = o.state.clamped_offset().x; }
    out.unwrap_or_default()
}

fn panel_inner(ui: &mut Ui, p: &Palette, st: &mut State, proj: &mut Project, probe: &mut Probe) -> Out {
    let mut out = Out::default();
    if st.table.is_none() && st.board.is_none() || st.key != (proj.dir.clone(), proj.top.clone(), proj.part.clone()) { st.rebuild(proj); }
    st.follow_ports(proj);
    let mut reload = false;
    let mut tbl = st.table.take();
    let brd = st.board.clone();
    {
        let (Some(board), Some(table)) = (brd.clone(), tbl.as_mut()) else {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("No shipped board for the part {}.", proj.part)).color(p.err));
            ui.label(RichText::new(format!("Pin Assignment works with the boards SIMILERA knows: {}. Choose one in Project Settings.", similera_core::pack::installed(|r| r.boards().iter().map(|b| b.title.clone()).collect::<Vec<_>>()).unwrap_or_default().join(", "))).color(p.dim));
            st.table = tbl;
            return out;
        };
        ui.add_space(6.0);
        ui.label(RichText::new(format!("{}   part {}   top module {}", board.display_name(), board.part.name, proj.top)).strong());
        ui.label(RichText::new(format!("Pin data: {}. {} pins on the board.", board.licence.pin_data, board.resources.len())).small().color(p.dim));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if wave::chip_button(ui, p, "Assign by name") {
                let before = table.assign.len();
                let left = table.auto_assign(&board);
                st.dirty = true;
                let text = assign_summary(table.assign.len() - before, &left);
                st.status = text.clone();
                out.info = Some(text);
            }
            if wave::chip_button(ui, p, "Clear all") { table.assign.clear(); st.dirty = true; st.status.clear(); }
            if wave::chip_button(ui, p, "Reload from file") { reload = true; }
            let can = !table.bits.is_empty();
            let write = if st.dirty && can { egui::Button::new(RichText::new("Write constraints").color(p.window)).fill(p.accent) } else { egui::Button::new("Write constraints") };
            if ui.add_enabled(can, write).on_hover_text(format!("Write the assignments as the project's constraints file (.{})", proj.pin_file())).clicked() {
                let msgs = table.check(&board);
                let x = table.write(&board, &proj.pin_file());
                match board::apply_xdc(proj, &x) {
                    Ok(name) => { out.toast = Some(format!("Wrote {name}{}", if msgs.iter().any(|m| m.sev == Sev::Error) { " (the table still has errors)" } else { "" })); out.wrote = true; st.dirty = false; st.status = format!("wrote {name}"); }
                    Err(e) => { out.toast = Some(format!("Could not write the constraints: {e}")); }
                }
            }
            if st.dirty { ui.label(RichText::new("changed, not written yet").color(p.warn)); }
            if !st.status.is_empty() { ui.label(RichText::new(&st.status).color(p.dim)); }
        });
        ui.add_space(6.0);
        let msgs = table.check(&board);
        // the pin checks also go to the Messages panel (S7: PIN-003 was shown only here); posted again only when they change. PIN-001 (a bit
        // without a pin) stays here: it is the normal state while pins are being chosen, and Assign by name names those bits in Messages
        let post: Vec<Msg> = msgs.iter().filter(|m| m.id != "PIN-001").cloned().collect();
        let sig: String = post.iter().map(|m| format!("{}:{}\n", m.id, m.text)).collect();
        if st.posted.as_ref() != Some(&sig) { st.posted = Some(sig); out.msgs = Some(post); }
        let (ne, nw) = (msgs.iter().filter(|m| m.sev == Sev::Error).count(), msgs.iter().filter(|m| m.sev == Sev::Warning).count());
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} port bits, {} assigned", table.bits.len(), table.assign.len())).color(p.dim));
            ui.label(RichText::new(if ne == 0 { "no errors".to_string() } else { format!("{ne} error(s)") }).color(if ne == 0 { p.ok } else { p.err }));
            if nw > 0 { ui.label(RichText::new(format!("{nw} warning(s)")).color(p.warn)); }
        });
        ui.add_space(4.0);
        // GS-20b: a click on a part of the Board pane selects its port bit here; a part with no port bit says so
        if probe.res.is_some() && !probe.text.is_empty() { ui.label(RichText::new(format!("Board: {}", probe.text)).color(if probe.bit.is_some() { p.accent } else { p.warn }).small()); }
        // 9f: the board's picture, in a window of its own (the pane is too small for it); a click on a part gives it to the selected port bit and
        // goes on to the next bit without a pin
        if !table.bits.is_empty() && st.pic.load(&board) {
            let free = |t: &PinTable, from: usize| (0..t.bits.len()).map(|k| (from + k) % t.bits.len()).find(|i| !t.assign.contains_key(&t.bits[*i].name));
            if ui.selectable_label(st.show_pic, "Assign on the board picture").on_hover_text("Opens a picture of the board: click the LED, switch, button or pin for each port bit").clicked() {
                st.show_pic = !st.show_pic;
                if st.show_pic && probe.bit.is_none() { probe.select_bit(&table.bits[free(table, 0).unwrap_or(0)].name.clone()); }
            }
            if st.show_pic {
                let mut open = !crate::esc_top(ui.ctx(), PIC_TITLE);
                let screen = ui.ctx().content_rect().shrink(8.0);
                let w = (screen.width() - 24.0).min(620.0);
                egui::Window::new(PIC_TITLE).id(egui::Id::new(PIC_TITLE)).open(&mut open).collapsible(false).resizable(false).constrain_to(screen).default_pos(screen.center() - vec2(w, 640.0f32.min(screen.height())) * 0.5).show(ui.ctx(), |ui| {
                    ui.set_width(w);
                    let n = table.bits.len();
                    let at = probe.bit.as_ref().and_then(|b| table.bits.iter().position(|x| x.name == *b));
                    ui.horizontal(|ui| {
                        let step = |ui: &mut Ui, ic: Icon, name: &str| { let r = ui.add_sized([26.0, 24.0], egui::Button::new("")); icons::paint(ui.painter(), r.rect.center(), 6.0, ic, p.text); crate::a11y::name(&r, name, true); r.on_hover_text(name).clicked() };
                        if step(ui, Icon::StepPrev, "Previous port bit") { probe.select_bit(&table.bits[at.map_or(0, |i| (i + n - 1) % n)].name.clone()); probe.scroll = true; }
                        if step(ui, Icon::StepNext, "Next port bit") { probe.select_bit(&table.bits[at.map_or(0, |i| (i + 1) % n)].name.clone()); probe.scroll = true; }
                        if let Some(b) = at.map(|i| &table.bits[i]) {
                            ui.label(RichText::new(&b.name).monospace().size(15.0).strong().color(p.accent));
                            ui.label(RichText::new(if b.inout { "both directions" } else if b.input { "input" } else { "output" }).color(p.dim));
                            ui.label(match table.assign.get(&b.name).and_then(|a| board.by_id(a)) { Some(r) => format!("on {}, pin {}", r.label, r.pin), None => "no pin yet: click its part".to_string() });
                        }
                    });
                    ui.add_space(4.0);
                    let bit = at.map(|i| table.bits[i].clone());
                    let tall = (screen.height() - 120.0).max(120.0);
                    match st.pic.show(ui, p, table, &board, bit.as_ref(), tall) {
                        Some(Ok(id)) => if let (Some(b), Some(i)) = (bit, at) {
                            let had = table.assign.contains_key(&b.name);
                            st.pic_line = format!("{} is now on {}", b.name, board.by_id(&id).map_or(id.as_str(), |r| r.label.as_str()));
                            table.assign.insert(b.name.clone(), id); st.dirty = true;
                            // a bit that had a pin stays selected: a second click on the same part is for the next line of that part
                            if let (false, Some(k)) = (had, free(table, i)) { probe.select_bit(&table.bits[k].name.clone()); probe.scroll = true; }
                        },
                        Some(Err(e)) => st.pic_line = e,
                        None => {}
                    }
                    ui.add_space(4.0);
                    // one line that is always there, so the picture does not move when its text changes
                    let line = if st.pic_line.is_empty() { "Green: parts in use. Write constraints saves the pins." } else { st.pic_line.as_str() };
                    ui.add(egui::Label::new(RichText::new(line).color(p.dim)).truncate());
                });
                st.show_pic &= open;
                if !st.show_pic { st.pic_line.clear(); }
            }
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| { ui.add_sized([98.0, 14.0], egui::Label::new(RichText::new("PORT BIT").size(11.0).color(p.dim))); ui.add_sized([30.0, 14.0], egui::Label::new(RichText::new("DIR").size(11.0).color(p.dim))); ui.label(RichText::new("BOARD PIN   (standard: hover the pin)").size(11.0).color(p.dim)); });
        let h = ui.available_height() - 110.0;
        let mut now_open: Option<usize> = None;
        let mut tsa = egui::ScrollArea::vertical().id_salt("pins_tbl").max_height(h.max(140.0)).auto_shrink([false, false]);
        if st.pick_open.is_some() { tsa = tsa.vertical_scroll_offset(st.lock.1); }
        let tout = tsa.show(ui, |ui| {
            let bits = table.bits.clone();
            for (i, bit) in bits.iter().enumerate() {
                let cur = table.assign.get(&bit.name).cloned();
                let res = cur.as_ref().and_then(|id| board.by_id(id));
                let dup = cur.as_ref().map_or(false, |c| table.assign.values().filter(|v| *v == c).count() > 1);
                let selected = probe.is_selected(&bit.name);
                let row = egui::Frame::new().fill(if selected { p.sel } else { Color32::TRANSPARENT }).show(ui, |ui| ui.horizontal(|ui| {
                    let name = ui.add_sized([98.0, 22.0], egui::Label::new(RichText::new(&bit.name).monospace().color(if cur.is_none() { p.err } else { p.text }).size(12.5)).truncate().sense(egui::Sense::click()));
                    if name.on_hover_text("Click: show this port bit's part on the Board pane").clicked() { probe.select_bit(&bit.name); }
                    ui.add_sized([30.0, 22.0], egui::Label::new(RichText::new(if bit.input { "in" } else { "out" }).color(p.dim)));
                    let label = res.map_or("(none)".to_string(), |r| format!("{}   {}", r.label, r.group));
                    let mut pick: Option<Option<String>> = None;
                    let cw = (ui.available_width() - 52.0).clamp(90.0, 260.0);
                    // S8: a click into the filter must not close the list (CloseOnClick did), so the list closes on a click outside it, on a
                    // choice, or on Esc; the filter is emptied and gets the keyboard when the list opens
                    let was_open = st.pick_open == Some(i);
                    egui::ComboBox::from_id_salt(("pin_pick", i)).width(cw).selected_text(label).height(320.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
                        now_open = Some(i);
                        // the list keeps its height while the filter leaves few rows: it shrank around them and hid the only match (J15) below its edge
                        ui.set_min_height(LIST_H);
                        if !was_open { st.filter.clear(); }
                        let f = ui.add(egui::TextEdit::singleline(&mut st.filter).id(egui::Id::new(("pin_filter", i))).hint_text("filter (name, group, pin)").desired_width(220.0));
                        if !was_open { f.request_focus(); }
                        if ui.selectable_label(cur.is_none(), "(none)").clicked() { pick = Some(None); }
                        let q = st.filter.trim().to_lowercase();
                        for r in board.resources.iter().filter(|r| filter_keeps(r, &q)) {
                            let same_dir = !((bit.input && r.dir == "out") || (!bit.input && r.dir == "in"));
                            let txt = format!("{:<14} {:<4} {}", r.label, r.pin, r.group);
                            if ui.selectable_label(cur.as_deref() == Some(r.id.as_str()), RichText::new(txt).monospace().color(if same_dir { p.text } else { p.dim })).clicked() { pick = Some(Some(r.id.clone())); }
                        }
                        if pick.is_some() { ui.close(); }
                    });
                    if let Some(c) = pick { match c { Some(id) => { table.assign.insert(bit.name.clone(), id); } None => { table.assign.remove(&bit.name); } } st.dirty = true; }
                    let pr = ui.add_sized([42.0, 22.0], egui::Label::new(RichText::new(res.map_or("-", |r| r.pin.as_str())).monospace().color(if dup { p.err } else { p.text })));
                    if let Some(r) = res { pr.on_hover_text(format!("{}  I/O standard {}{}", r.label, r.std, if dup { "  (pin used twice)" } else { "" })); }
                })).response;
                if selected && probe.scroll { row.scroll_to_me(Some(egui::Align::Center)); probe.scroll = false; }
            }
        });
        if st.pick_open.is_none() { st.lock.1 = tout.state.clamped_offset().y; }
        st.pick_open = now_open;
        ui.add_space(6.0);
        ui.separator();
        egui::ScrollArea::vertical().id_salt("pins_msgs").max_height(90.0).auto_shrink([false, true]).show(ui, |ui| {
            if msgs.is_empty() { ui.label(RichText::new("All port bits have a pin, no pin is used twice, no direction conflicts.").color(p.ok)); }
            for m in &msgs {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), egui::Sense::hover());
                ui.painter().circle_filled(egui::pos2(r.left() + 6.0, r.center().y), 3.5, sev_col(p, m.sev));
                ui.painter().text(egui::pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, format!("{}  {}", m.id, m.text), crate::fonts::mono(12.5), p.text);
            }
        });
        let _ = (CornerRadius::ZERO, vec2(0.0, 0.0), Align2::CENTER_CENTER);
    }
    st.table = tbl;
    if reload { st.rebuild(proj); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{accesskit::Role, pos2, Event, Modifiers, PointerButton, Pos2, Rect};

    fn led4(tag: &str) -> Project {
        let d = std::env::temp_dir().join(format!("similera-pins-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Project::create(&d, "led4").unwrap()
    }

    /// A pane of the right dock's width in a window.
    struct Win { ctx: egui::Context, st: State, probe: Probe, t: f64 }
    impl Win {
        fn new() -> Win { let ctx = egui::Context::default(); ctx.enable_accesskit(); crate::theme::apply(&ctx, &crate::theme::palette_by_id("light")); Win { ctx, st: State::default(), probe: Probe::default(), t: 0.0 } }
        fn frame(&mut self, proj: &mut Project, events: Vec<Event>) -> egui::FullOutput {
            self.t += 0.05;
            let p = crate::theme::palette_by_id("light");
            let ri = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480.0, 760.0))), time: Some(self.t), events, focused: true, ..Default::default() };
            let (st, probe) = (&mut self.st, &mut self.probe);
            let mut o = self.ctx.run_ui(ri, |ui| { let _ = panel(ui, &p, st, proj, probe); });
            o.textures_delta.clear();
            o
        }
        fn click(&mut self, proj: &mut Project, q: Pos2) {
            let b = |pressed| Event::PointerButton { pos: q, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            for e in [vec![Event::PointerMoved(q)], vec![b(true)], vec![b(false)]] { self.frame(proj, e); }
        }
    }
    fn nodes(o: &egui::FullOutput, role: Role) -> Vec<(String, Rect)> {
        o.platform_output.accesskit_update.as_ref().map(|u| u.nodes.iter().filter(|n| n.1.role() == role).filter_map(|n| n.1.bounds().map(|b| (n.1.label().or(n.1.value()).unwrap_or("").to_string(), Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))))).collect()).unwrap_or_default()
    }
    /// Every painted text whose middle lies inside the clip of its shape (what can be read on the screen).
    fn visible_texts(o: &egui::FullOutput) -> Vec<(String, Pos2)> {
        fn walk(s: &egui::Shape, clip: Rect, v: &mut Vec<(String, Pos2)>) {
            match s { egui::Shape::Text(t) => { let c = Rect::from_min_size(t.pos, t.galley.size()).center(); if clip.contains(pos2(t.pos.x + 4.0, c.y)) { v.push((t.galley.text().to_string(), pos2(t.pos.x + 4.0, c.y))); } } egui::Shape::Vec(x) => for s in x { walk(s, clip, v); }, _ => {} }
        }
        let mut v = vec![]; for c in &o.shapes { walk(&c.shape, c.clip_rect, &mut v); } v
    }

    /// 1.0.2: with the filter J15 the list shrank and its only match lay below the edge. The match is on the screen and a click takes it.
    #[test]
    fn an_exact_pin_filter_shows_its_match() {
        let mut proj = led4("filter");
        let i = proj.top_doc().unwrap();
        proj.docs[i].text = proj.docs[i].text.replace("input  wire       clk,", "input  wire       clk,\n    input  wire       sw0,");
        let mut w = Win::new();
        for _ in 0..3 { w.frame(&mut proj, vec![]); }
        let o = w.frame(&mut proj, vec![]);
        let mut lists = nodes(&o, Role::ComboBox);
        lists.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        let combo = lists[1].1; // clk, sw0, led[0] ...
        assert!(w.st.table.as_ref().unwrap().bits[1].name == "sw0");
        w.click(&mut proj, combo.center());
        for _ in 0..4 { w.frame(&mut proj, vec![]); }
        for c in ["J", "1", "5"] { w.frame(&mut proj, vec![Event::Text(c.into())]); }
        for _ in 0..6 { w.frame(&mut proj, vec![]); }
        assert_eq!(w.st.filter, "J15");
        let o = w.frame(&mut proj, vec![]);
        let hit = visible_texts(&o).into_iter().find(|t| t.0.starts_with("sw[0]") && t.0.contains("J15")).unwrap_or_else(|| panic!("the match is not visible: {:?}", visible_texts(&o)));
        w.click(&mut proj, hit.1);
        w.frame(&mut proj, vec![]);
        let t = w.st.table.as_ref().unwrap();
        assert_eq!(w.st.board.as_ref().unwrap().by_id(&t.assign["sw0"]).unwrap().pin, "J15");
        let _ = std::fs::remove_dir_all(proj.dir.parent().unwrap());
    }

    /// 1.0.2: a port added in the editor did not come into an open pin table. With unwritten changes the chosen pins stay, and a port that is
    /// away for a moment (its line is being typed) gets its pin back.
    #[test]
    fn the_open_table_follows_the_ports() {
        let mut proj = led4("ports");
        let i = proj.top_doc().unwrap();
        let old = proj.docs[i].text.clone();
        let new = old.replace("input  wire       clk,", "input  wire       clk,\n    input  wire       sw0,");
        assert_ne!(old, new);
        let mut st = State::default();
        st.rebuild(&proj);
        let names = |st: &State| st.table.as_ref().unwrap().bits.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&st), ["clk", "led[0]", "led[1]", "led[2]", "led[3]"]);
        proj.docs[i].text = new.clone(); st.follow_ports(&proj);
        assert_eq!(names(&st), ["clk", "sw0", "led[0]", "led[1]", "led[2]", "led[3]"]);
        assert_eq!(st.table.as_ref().unwrap().assign.len(), 5, "the pins of the constraints file stay");
        let j15 = st.board.as_ref().unwrap().resources.iter().find(|r| r.pin == "J15").unwrap().id.clone();
        st.table.as_mut().unwrap().assign.insert("sw0".into(), j15.clone()); st.dirty = true;
        proj.docs[i].text = old; st.follow_ports(&proj);
        assert_eq!((names(&st).len(), st.table.as_ref().unwrap().assign.len()), (5, 5));
        proj.docs[i].text = new; st.follow_ports(&proj);
        assert_eq!(st.table.as_ref().unwrap().assign.get("sw0"), Some(&j15));
        assert!(st.dirty);
        let _ = std::fs::remove_dir_all(proj.dir.parent().unwrap());
    }

    /// 9f: a click on the picture gives the part to the selected bit and goes on; a part that cannot take the bit says so; without a selected bit
    /// nothing changes.
    #[test]
    fn a_click_on_the_picture_assigns_and_goes_on() {
        let mut proj = led4("picture");
        let mut w = Win::new();
        w.st.show_pic = true;
        for _ in 0..4 { w.frame(&mut proj, vec![]); }
        let l = similera_core::boardlayout::Layout::for_board(w.st.board.as_ref().unwrap()).unwrap().unwrap();
        let spot = |w: &Win, res: &str| { let (o, s) = w.st.pic.at.expect("drawn"); let b = crate::ui_board::hit_box(l.shapes_of(res)[0]).unwrap(); o + vec2(b.0 + b.2 * 0.5, b.1 + b.3 * 0.5) * s };
        w.st.table.as_mut().unwrap().assign.clear();
        let q = spot(&w, "led5");
        w.click(&mut proj, q);
        assert!(w.st.table.as_ref().unwrap().assign.is_empty() && w.st.pic_line.starts_with("Select a port bit"), "{}", w.st.pic_line);
        w.probe.select_bit("led[0]");
        w.click(&mut proj, q);
        assert_eq!(w.st.table.as_ref().unwrap().assign.get("led[0]").map(String::as_str), Some("led5"));
        assert!(w.st.dirty && w.probe.bit.as_deref() == Some("led[1]"), "{:?}", w.probe.bit);
        let q = spot(&w, "sw3");
        w.click(&mut proj, q);
        assert!(!w.st.table.as_ref().unwrap().assign.contains_key("led[1]") && w.st.pic_line.contains("cannot take it"), "a switch cannot show an output: {}", w.st.pic_line);
        // the buttons beside the name go through the bits, and the state is said in words
        let o = w.frame(&mut proj, vec![]);
        let prev = nodes(&o, Role::Button).into_iter().find(|n| n.0 == "Previous port bit").expect("a button").1.center();
        w.click(&mut proj, prev);
        assert_eq!(w.probe.bit.as_deref(), Some("led[0]"));
        let _ = std::fs::remove_dir_all(&proj.dir);
    }

    /// S10: Assign by name says what it matched and names the ports it could not match.
    #[test]
    fn assign_summary_names_the_ports_left() {
        assert_eq!(super::assign_summary(17, &["w".into(), "z".into(), "CLK0".into()]), "Assign by name: 17 port bit(s) matched; no board pin of the same name for w, z, CLK0: choose their pins from the list");
        assert_eq!(super::assign_summary(4, &[]), "Assign by name: 4 port bit(s) matched");
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Pin Assignment window (spec 4.4 GB-W2): the ports of the top module against the pins of the board, assigned by a dropdown or by name, checked
// (`PIN-001` unassigned, `PIN-002` pin used twice, `PIN-003` direction), written as the project's constraints file. The table is read from the
// constraints file, so the file stays the single source of truth; drag and drop is not implemented (dropdown only).
use crate::theme::Palette;
use crate::ui_board::Probe;
use crate::wave;
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, RichText, Ui};
use similera_core::board::{self, BoardPack, PinTable};
use similera_core::messages::{Msg, Sev};
use similera_core::project::Project;
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    table: Option<PinTable>,
    board: Option<BoardPack>,
    /// the project the table was built for (folder, top, part): rebuilt when it changes
    key: (PathBuf, String, String),
    filter: String,
    pub dirty: bool,
    status: String,
    /// the pin messages last handed to the Messages panel (id and text per line)
    posted: Option<String>,
    /// S8: the row whose BOARD PIN list is open (its filter gets the keyboard when it opens) and the table's scroll offsets, held while it is open
    pick_open: Option<usize>,
    lock: (f32, f32),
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
    }
}

fn sev_col(p: &Palette, s: Sev) -> Color32 { match s { Sev::Error => p.err, Sev::Important => p.warn, Sev::Warning => p.warn, Sev::Info => p.info } }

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
    let mut reload = false;
    let mut tbl = st.table.take();
    let brd = st.board.clone();
    {
        let (Some(board), Some(table)) = (brd.clone(), tbl.as_mut()) else {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("No shipped board for the part {}.", proj.part)).color(p.err));
            ui.label(RichText::new("Pin Assignment works with the shipped Nexys A7 boards (xc7a100tcsg324-1, xc7a50tcsg324-1).").color(p.dim));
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
            if ui.add_enabled(can, egui::Button::new("Write constraints")).on_hover_text("Write the assignments as the project's constraints file (.xdc)").clicked() {
                let msgs = table.check(&board);
                let x = table.write_xdc(&board);
                match board::apply_xdc(proj, &x) {
                    Ok(name) => { out.toast = Some(format!("Wrote {name}{}", if msgs.iter().any(|m| m.sev == Sev::Error) { " (the table still has errors)" } else { "" })); out.wrote = true; st.dirty = false; st.status = format!("wrote {name}"); }
                    Err(e) => { out.toast = Some(format!("Could not write the constraints: {e}")); }
                }
            }
            if st.dirty { ui.label(RichText::new("changed, not written").color(p.warn)); }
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
                        if !was_open { st.filter.clear(); }
                        let f = ui.add(egui::TextEdit::singleline(&mut st.filter).id(egui::Id::new(("pin_filter", i))).hint_text("filter (name, group, pin)").desired_width(220.0));
                        if !was_open { f.request_focus(); }
                        if ui.selectable_label(cur.is_none(), "(none)").clicked() { pick = Some(None); }
                        let q = st.filter.trim().to_lowercase();
                        for r in board.resources.iter().filter(|r| q.is_empty() || r.label.to_lowercase().contains(&q) || r.group.to_lowercase().contains(&q) || r.pin.to_lowercase() == q) {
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
    /// S10: Assign by name says what it matched and names the ports it could not match.
    #[test]
    fn assign_summary_names_the_ports_left() {
        assert_eq!(super::assign_summary(17, &["w".into(), "z".into(), "CLK0".into()]), "Assign by name: 17 port bit(s) matched; no board pin of the same name for w, z, CLK0: choose their pins from the list");
        assert_eq!(super::assign_summary(4, &[]), "Assign by name: 4 port bit(s) matched");
    }
}

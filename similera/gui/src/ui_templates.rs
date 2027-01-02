// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Language Templates dialog (spec 4.6, GB-T1): the list of the templates of the core (built in, the bundle's `templates/` folder and the per-user folder), a
// search box and a language filter, a form for the placeholders (names, width, reset polarity), a live preview, "Insert at cursor" and "New file".
// Templates are plain text and never executed. The dialog only decides; main.rs does the insertion in the editor and the file creation.
use crate::theme::Palette;
use crate::{syntax, wave};
use eframe::egui::{self, vec2, Align2, FontId, RichText, Ui};
use similera_core::templates::{self, ParamKind, Template};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct State {
    pub open: bool,
    list: Vec<Template>,
    loaded: bool,
    sel: String,
    search: String,
    lang: usize, // 0 all, 1 SystemVerilog, 2 Verilog
    vals: BTreeMap<String, String>,
    vals_for: String,
    prev_pol: String,
}

pub enum Out { None, Insert(String), NewFile { name: String, text: String } }

impl State {
    pub fn open_dialog(&mut self) { self.open = true; self.loaded = false; }

    fn reload(&mut self, bundle: Option<&std::path::Path>) {
        self.list = templates::all(bundle, templates::user_dir().as_deref());
        self.loaded = true;
        if !self.list.iter().any(|t| t.id == self.sel) { self.sel = self.list.first().map(|t| t.id.clone()).unwrap_or_default(); self.vals_for.clear(); }
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.search.to_lowercase();
        self.list.iter().enumerate().filter(|(_, t)| {
            (self.lang == 0 || (self.lang == 1 && t.lang == "sv") || (self.lang == 2 && t.lang == "v"))
                && (q.is_empty() || t.name.to_lowercase().contains(&q) || t.description.to_lowercase().contains(&q) || t.id.contains(&q))
        }).map(|(i, _)| i).collect()
    }
}

/// The groups of the list, in their order.
const KINDS: [(&str, &str); 3] = [("module", "Modules"), ("snippet", "Pieces of code"), ("testbench", "Testbenches")];
fn kind_of(t: &Template) -> &'static str { match (t.test.as_str(), t.placement.as_str()) { ("sim", _) => "testbench", (_, "cursor") => "snippet", _ => "module" } }

/// The value of one parameter: a field that matches the parameter kind. Returns true if the value changed.
fn param_field(ui: &mut Ui, p: &templates::Param, v: &mut String) -> bool {
    let before = v.clone();
    match &p.kind {
        ParamKind::Ident => { ui.add(egui::TextEdit::singleline(v).desired_width(150.0).font(egui::TextStyle::Monospace)); }
        ParamKind::Int { min, max } => {
            let mut n: u32 = v.trim().parse().unwrap_or(*min);
            if ui.add(egui::DragValue::new(&mut n).range(*min..=*max).speed(0.2)).changed() { *v = n.to_string(); }
        }
        ParamKind::Choice(c) => {
            egui::ComboBox::from_id_salt(("tplp", &p.id)).selected_text(v.clone()).width(110.0).show_ui(ui, |ui| { for x in c { ui.selectable_value(v, x.clone(), x); } });
        }
    }
    *v != before
}

/// Shows the dialog. `can_insert`: a Verilog or SystemVerilog source is open in the editor; `target`: its name (for the button tip).
pub fn show(ctx: &egui::Context, st: &mut State, p: &Palette, bundle: Option<&std::path::Path>, can_insert: bool, target: &str) -> Out {
    let mut out = Out::None;
    if !st.open { return out; }
    if !st.loaded { st.reload(bundle); }
    let mut open = true;
    let vis = st.visible();
    // S13 (B1): the dialog stays inside the part of the window the taskbar does not cover, is never taller than it, and its right column
    // scrolls inside (the buttons stay at the bottom) instead of growing past the screen
    let area = crate::dlgutil::dialog_area(ctx);
    let size = vec2(760.0f32.min(area.width()), 520.0f32.min(area.height()));
    let resp = egui::Window::new("Language Templates").open(&mut open).collapsible(false).resizable(true).default_size(size).min_size(vec2(420.0f32.min(area.width()), 260.0f32.min(area.height()))).max_size(area.size())
        .constrain_to(area).anchor(Align2::CENTER_CENTER, area.center() - ctx.content_rect().center()).show(ctx, |ui| {
        let body_h = ui.available_height().min(area.height() - 40.0).max(160.0);
        ui.set_max_height(body_h);
        ui.horizontal_top(|ui| {
            // ---- left: list
            ui.vertical(|ui| {
                ui.set_width(230.0);
                ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Search templates").desired_width(220.0));
                ui.horizontal(|ui| {
                    for (i, l) in ["All", "SystemVerilog", "Verilog"].iter().enumerate() { if wave::tool_toggle(ui, p, l, st.lang == i, "Filter by language") { st.lang = i; } }
                });
                ui.add_space(4.0);
                let h = (ui.available_height() - 34.0).max(80.0);
                egui::ScrollArea::vertical().id_salt("tpl_list").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                    for (k, (kind, title)) in KINDS.iter().enumerate() {
                        let mut first = true;
                        for &i in vis.iter().filter(|i| kind_of(&st.list[**i]) == *kind) {
                            if std::mem::take(&mut first) { if k > 0 { ui.add_space(6.0); } ui.label(RichText::new(title.to_uppercase()).small().color(p.dim)); }
                            let t = &st.list[i];
                            let r = ui.add(egui::Button::selectable(t.id == st.sel, RichText::new(&t.name)).min_size(vec2(216.0, 24.0))).on_hover_text(format!("{} ({kind}, {})", t.description, if t.lang == "v" { "Verilog" } else { "SystemVerilog" }));
                            if r.clicked() { st.sel = t.id.clone(); }
                        }
                    }
                    if vis.is_empty() { ui.label(RichText::new("No template matches.").color(p.dim)); }
                });
                ui.add_space(2.0);
                match templates::user_dir() {
                    Some(d) => { ui.label(RichText::new(format!("Your templates: {}", d.display())).small().color(p.dim)).on_hover_text("Plain text .tpl files in this folder are added to the list (and override a template of the same name). They are never run."); }
                    None => {}
                }
                if wave::chip_button(ui, p, "Reload") { st.reload(bundle); }
            });
            ui.separator();
            // ---- right: details
            ui.vertical(|ui| {
                let Some(t) = st.list.iter().find(|t| t.id == st.sel).cloned() else { ui.label("Choose a template."); return };
                if st.vals_for != t.id { st.vals = templates::default_values(&t); st.vals_for = t.id.clone(); st.prev_pol = st.vals.get("rst_pol").cloned().unwrap_or_default(); }
                let rendered = templates::render(&t, &st.vals);
                // the text, the values and the preview scroll; the button row below them always stays visible
                let col_h = (body_h - 40.0).max(100.0);
                egui::ScrollArea::vertical().id_salt("tpl_details").max_height(col_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new(&t.name).strong().size(16.0));
                ui.label(RichText::new(&t.description).color(p.dim));
                if t.test == "sim" { ui.label(RichText::new(format!("Tests the `{}` template: create both files and keep the same names.", t.design.clone().unwrap_or_default())).small().color(p.dim)); }
                ui.add_space(4.0);
                match &rendered {
                    Err(e) => { ui.add_space(4.0); ui.label(RichText::new(format!("TPL-001: {e}")).color(p.err)); }
                    Ok(text) => {
                        ui.add_space(4.0);
                        let font = FontId::monospace(13.0);
                        // the preview fills what the values under it leave of the column, at least 120 points (then the column scrolls)
                        let h = (col_h - ui.min_rect().height() - 40.0 - if t.params.is_empty() { 0.0 } else { 30.0 + 30.0 * t.params.len() as f32 }).max(120.0);
                        egui::Frame::new().fill(p.editor).stroke(egui::Stroke::new(1.0, p.border)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                            egui::ScrollArea::both().id_salt("tpl_preview").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                                let job = syntax::job(text, syntax::Lang::Verilog, p, &font, &[], None);
                                ui.add(egui::Label::new(job).extend());
                            });
                        });
                    }
                }
                if !t.params.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("NAMES AND VALUES").small().color(p.dim));
                    egui::Grid::new("tpl_params").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        for pr in &t.params {
                            ui.label(&pr.label);
                            let mut v = st.vals.get(&pr.id).cloned().unwrap_or_else(|| pr.default.clone());
                            if param_field(ui, pr, &mut v) {
                                // switching the reset polarity also switches the usual reset name, unless the author typed another one
                                if pr.id == "rst_pol" {
                                    let (old, new) = (st.prev_pol.clone(), v.clone());
                                    let usual = |pol: &str| if pol == "high" { "rst" } else { "rst_n" };
                                    if st.vals.get("rst").map_or(false, |r| r == usual(&old)) { st.vals.insert("rst".into(), usual(&new).into()); }
                                    st.prev_pol = new;
                                }
                                st.vals.insert(pr.id.clone(), v);
                            }
                            ui.end_row();
                        }
                    });
                }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ok = rendered.is_ok();
                    let to_cursor = can_insert && t.test != "sim";
                    let main = |s: &str, on: bool| if on && ok { egui::Button::new(RichText::new(s).color(egui::Color32::WHITE).strong()).fill(p.accent) } else { egui::Button::new(s) };
                    let ins = ui.add_enabled(ok && to_cursor, main("Insert at cursor", to_cursor)).on_hover_text(if can_insert { format!("Insert into {target} (Ctrl+Z undoes it)") } else { "Open a Verilog or SystemVerilog file in the editor first".into() }).on_disabled_hover_text(if !can_insert { "Open a Verilog or SystemVerilog file in the editor first".to_string() } else if t.test == "sim" { "A testbench is a file of its own: use New file".to_string() } else { "Fix the values first".to_string() });
                    if ins.clicked() { if let Ok(text) = &rendered { out = Out::Insert(text.clone()); } }
                    let nf = ui.add_enabled(ok, main("New file", !to_cursor)).on_hover_text("Create a source file in the project from this template").on_disabled_hover_text("Fix the values first");
                    if nf.clicked() { if let Ok(text) = &rendered { out = Out::NewFile { name: templates::file_name(&t, text), text: text.clone() }; } }
                    if ui.add_enabled(ok, egui::Button::new("Copy")).on_hover_text("Copy the text to the clipboard").clicked() { if let Ok(text) = &rendered { crate::export::copy_text(ui.ctx(), text.clone()); } }
                });
            });
        });
    });
    if let Some(r) = resp { if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(r.response.layer_id) { open = false; } }    st.open = open && matches!(out, Out::None); // inserting or creating closes the dialog
    out
}


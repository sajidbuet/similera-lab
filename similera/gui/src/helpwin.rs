// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The Help window (2.0.0 phase 9f): the topics at the left, a search over their text, one topic at the right. It replaces a window for each text. The texts of
//! the steps, the live runs, the breadboard and the USB driver are those of the core (also printed by the command line).
use crate::{a11y, theme::Palette, web};
use eframe::egui::{self, vec2, Align2, RichText, Ui};
use similera_core::{drivers, livehelp, steps};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Topic { #[default] Window, Keys, /** an entry of `steps::KEYS` */ Step(usize), Live, Breadboard, Usb }

#[derive(Default)]
pub struct State { pub open: bool, pub topic: Topic, pub search: String }

impl State { pub fn show(&mut self, t: Topic) { self.open = true; self.topic = t; self.search.clear(); } }

pub const TITLE: &str = "SIMILERA Help";

pub const SHORTCUTS: [(&str, &str); 25] = [
    ("F5", "Run Simulation"), ("F6", "Run Synthesis"), ("F7", "Run Implementation"), ("F8", "Generate Bitstream"),
    ("Ctrl+N", "New project"), ("Ctrl+O", "Open project"), ("Ctrl+S", "Save the open file"), ("Ctrl+Shift+S", "Save all files"),
    ("Ctrl+Shift+P", "Find a command"), ("Ctrl+F", "Find in the file"), ("Ctrl+H", "Find and replace"), ("Ctrl+Shift+F", "Find in all files"), ("Ctrl+G", "Go to a line"),
    ("Ctrl+/", "Comment or uncomment lines"), ("Ctrl+Space", "Complete a word"), ("Ctrl+Z, Ctrl+Y", "Undo, redo"), ("Ctrl+T", "Language templates"),
    ("Ctrl+B", "Fold or unfold the left pane"), ("Ctrl+Alt+B", "Fold or unfold the right pane"), ("Ctrl+J", "Fold or unfold the Output pane"),
    ("Ctrl+Shift+M", "Maximize Pane, Restore Panes"),
    ("Ctrl+\\", "Split view"), ("Ctrl+F1", "Collapse or pin the ribbon"), ("Ctrl +, Ctrl -, Ctrl+0", "Larger, smaller, normal editor text"), ("F11", "Full screen"),
];

/// Every topic, in the order of the list.
pub fn topics() -> Vec<Topic> {
    let mut v = vec![Topic::Window, Topic::Keys];
    v.extend((0..steps::KEYS.len()).map(Topic::Step));
    v.extend([Topic::Live, Topic::Breadboard, Topic::Usb]);
    v
}

pub fn title(t: Topic) -> String {
    match t {
        Topic::Window => "The window".into(), Topic::Keys => "Keyboard shortcuts".into(),
        Topic::Step(i) => steps::KEYS.get(i).and_then(|k| steps::info(k)).map_or(String::new(), |e| e.title.clone()),
        Topic::Live => livehelp::LIVE_HELP_TITLE.into(), Topic::Breadboard => livehelp::BREADBOARD_HELP_TITLE.into(), Topic::Usb => drivers::USB_HELP_TITLE.into(),
    }
}

/// The text of a topic as (heading, body) pairs.
pub fn sections(t: Topic) -> Vec<(String, String)> {
    let own = |v: Vec<drivers::HelpSection>| v.into_iter().map(|s| (s.heading.to_string(), s.body)).collect();
    match t {
        Topic::Window => [
            ("The four layouts", "Write, Simulate, Board and Build in the title bar arrange the panes for one kind of work. Open files stay open. You can still move or fold any pane; click the word again to arrange the window anew."),
            ("Flow Navigator", "The steps of a lab in their order, at the left. The step marked \"next\" is the one to do now; a check or a cross shows how a step ended. Less used commands are under More."),
            ("Sources", "The files of the project, below the navigator. A double-click opens a file, a right-click shows what can be done with it."),
            ("Output", "Messages shows the result of the last step in one line, with a button for the next step or the first error. Consoles has the full text of the tools, Reports the size and the speed of the design."),
            ("Folded panes", "Properties, Pin Assignment and Hardware start folded at the right edge. A click on a name shows the pane for a moment, a double-click keeps it open."),
            ("Cannot find something?", "Ctrl+Shift+P finds a command by a few letters of its name."),
        ].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        Topic::Keys => SHORTCUTS.iter().map(|(k, d)| (k.to_string(), d.to_string())).collect(),
        Topic::Step(i) => match steps::KEYS.get(i).and_then(|k| steps::info(k)) {
            Some(e) => [("What it does", &e.what), ("Tool", &e.tools), ("Reads", &e.reads), ("Writes", &e.writes), ("Typical time", &e.time), ("Tip", &e.tip)].into_iter().map(|(a, b)| (a.to_string(), b.clone())).collect(),
            None => vec![],
        },
        Topic::Live => own(livehelp::live_help(web::WEB)),
        Topic::Breadboard => own(livehelp::breadboard_help()),
        Topic::Usb => own(drivers::usb_driver_help()),
    }
}

/// The topics that contain every word of `search` in their title or text; all of them for an empty search.
pub fn matching(search: &str) -> Vec<Topic> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(str::to_string).collect();
    topics().into_iter().filter(|t| {
        if words.is_empty() { return true; }
        let all = format!("{} {}", title(*t), sections(*t).into_iter().map(|(a, b)| format!("{a} {b} ")).collect::<String>()).to_lowercase();
        words.iter().all(|w| all.contains(w.as_str()))
    }).collect()
}

fn text(ui: &mut Ui, p: &Palette, t: Topic) {
    ui.label(RichText::new(title(t)).size(17.0).strong());
    ui.add_space(4.0);
    if t == Topic::Keys {
        egui::Grid::new("help_keys").num_columns(2).spacing(vec2(18.0, 5.0)).show(ui, |ui| for (k, d) in SHORTCUTS { ui.label(RichText::new(k).monospace().color(p.accent)); ui.add(egui::Label::new(d).wrap()); ui.end_row(); });
        return;
    }
    for (h, b) in sections(t) {
        ui.add_space(6.0);
        ui.label(RichText::new(h).strong());
        for para in b.split('\n') { ui.add(egui::Label::new(para).wrap()); }
    }
    if t == Topic::Usb {
        ui.add_space(8.0);
        ui.label(RichText::new("Links (open in your browser; the author has not yet verified the FTDI and Digilent pages):").color(p.dim).small());
        for u in [drivers::FTDI_DRIVER_URL, drivers::DIGILENT_URL, drivers::ZADIG_URL] { ui.hyperlink_to(u, u); }
    }
}

pub fn show(ctx: &egui::Context, p: &Palette, st: &mut State) {
    if !st.open { return; }
    let mut open = !crate::esc_top(ctx, TITLE);
    let screen = ctx.content_rect();
    let (w, h) = ((screen.width() - 40.0).min(780.0), (screen.height() - 90.0).clamp(160.0, 540.0));
    egui::Window::new(TITLE).id(egui::Id::new(TITLE)).open(&mut open).collapsible(false).resizable(false).constrain_to(screen.shrink(8.0)).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.set_width(w);
        let found = matching(&st.search);
        // the text follows the search: when the topic shown is not among the matches, the first match is shown
        if !found.contains(&st.topic) { if let Some(t) = found.first() { st.topic = *t; } }
        let r = ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(f32::INFINITY).hint_text("Search the help"));
        a11y::name(&r, "Search the help", true);
        ui.add_space(6.0);
        if found.is_empty() { ui.label(RichText::new("No topic has these words.").color(p.dim)); ui.allocate_space(vec2(1.0, h - 60.0)); return; }
        if w < 560.0 {
            // a phone: the topics in a drop-down above the text
            let c = egui::ComboBox::from_id_salt("help_topic").width(w - 12.0).selected_text(title(st.topic)).show_ui(ui, |ui| for t in &found { ui.selectable_value(&mut st.topic, *t, title(*t)); });
            c.response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, "Help topic"));
            egui::ScrollArea::vertical().id_salt(("help_text", title(st.topic))).max_height(h - 80.0).auto_shrink([false, false]).show(ui, |ui| text(ui, p, st.topic));
            return;
        }
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(220.0, h - 50.0), egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("help_list").auto_shrink([false, false]).show(ui, |ui| for t in &found {
                    if *t == Topic::Step(0) || (*t == Topic::Live) { ui.add_space(6.0); }
                    if ui.selectable_label(st.topic == *t, title(*t)).clicked() { st.topic = *t; }
                });
            });
            ui.separator();
            ui.allocate_ui_with_layout(vec2(ui.available_width(), h - 50.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt(("help_text", title(st.topic))).auto_shrink([false, false]).show(ui, |ui| text(ui, p, st.topic));
            });
        });
    });
    st.open = open;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_topic_has_a_text_and_the_search_finds_it() {
        for t in topics() { assert!(!title(t).is_empty() && !sections(t).is_empty(), "{t:?}"); }
        assert_eq!(matching("").len(), topics().len());
        assert!(matching("ctrl+shift+p").contains(&Topic::Keys));
        assert!(matching("USB driver").contains(&Topic::Usb));
        assert!(matching("zzzz").is_empty());
    }
    #[test]
    fn the_window_opens_wide_and_on_a_phone() {
        for w in [390.0, 1200.0] {
            let mut st = State::default(); st.show(Topic::Breadboard);
            let out = a11y::testing::run_surface(vec2(w, 700.0), |ui| show(ui.ctx(), &crate::theme::palette_by_id("dark"), &mut st));
            assert!(st.open);
            assert!(a11y::testing::unnamed_clickables(&out).into_iter().all(|x| x.starts_with("Label") || x.starts_with("Text") || x.starts_with("Scroll")), "{:?}", a11y::testing::unnamed_clickables(&out));
        }
    }
}

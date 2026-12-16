// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Names for the hand-painted widgets (GS-6v item 7, the audit needs them): egui widgets that are drawn with the painter have no text of their own, so a
// screen reader and the UI Automation tree (the scripted audit) saw them as nameless. `name` and `selected` give a response a label, a role of a
// button (or a selectable item) and its enabled and selected state.
use eframe::egui;

/// Gives a clickable, painted widget a name and whether it is enabled.
pub fn name(resp: &egui::Response, label: &str, enabled: bool) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
}

/// Like [`name`] for rows that are drawn by the hundred: the label is only built when the accessibility tree asks for it.
pub fn lazy(resp: &egui::Response, enabled: bool, label: impl Fn() -> String) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label()));
}

/// Gives a painted choice (a tab, a card, a section) a name and whether it is the chosen one.
pub fn selected(resp: &egui::Response, label: &str, on: bool) {
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, label));
}

/// Headless check that every clickable widget of a surface has a name (the known-issue fix of 2026-12-04: the audit found painted chips, rows and
/// canvases without one). It runs a surface with the accessibility tree switched on and lists the nodes that can be clicked but have no label.
#[cfg(test)]
pub mod testing {
    use eframe::egui::{self, accesskit};

    /// Runs `ui_fn` for three frames (the tree is built from the second) with AccessKit on; returns the last frame's output.
    pub fn run_surface(size: egui::Vec2, mut ui_fn: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut last = None;
        for i in 0..3 {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size));
            raw.time = Some(0.05 * (i + 1) as f64);
            raw.focused = true;
            let mut o = ctx.run_ui(raw, |ui| ui_fn(ui));
            o.textures_delta.clear(); // never painted here: a debug build panics on dropped font texture deltas
            last = Some(o);
        }
        last.unwrap()
    }

    /// The nodes of the output's accessibility update that have a Click action.
    pub fn clickables(out: &egui::FullOutput) -> Vec<(String, String)> {
        let mut v = Vec::new();
        if let Some(u) = &out.platform_output.accesskit_update {
            for (id, node) in &u.nodes {
                if node.supports_action(accesskit::Action::Click) {
                    v.push((format!("{:?} {:?}", node.role(), id), node.label().unwrap_or("").to_string()));
                }
            }
        }
        v
    }

    /// The clickable nodes whose name is empty.
    pub fn unnamed_clickables(out: &egui::FullOutput) -> Vec<String> {
        clickables(out).into_iter().filter(|(_, l)| l.trim().is_empty()).map(|(n, _)| n).collect()
    }

    /// The checker itself must see the problem it is there for: a painted clickable without a name is reported, the same widget with one is not.
    #[test]
    fn the_checker_flags_an_unnamed_painted_widget_and_accepts_a_named_one() {
        let size = egui::vec2(300.0, 100.0);
        let bare = run_surface(size, |ui| { let _ = ui.allocate_exact_size(egui::vec2(80.0, 24.0), egui::Sense::click()); });
        assert_eq!(unnamed_clickables(&bare).len(), 1, "an unnamed painted clickable must be reported: {:?}", clickables(&bare));
        let named = run_surface(size, |ui| { let (_, r) = ui.allocate_exact_size(egui::vec2(80.0, 24.0), egui::Sense::click()); super::name(&r, "Test button", true); });
        assert!(unnamed_clickables(&named).is_empty(), "{:?}", clickables(&named));
        assert_eq!(clickables(&named).len(), 1);
        let lazy = run_surface(size, |ui| { let (_, r) = ui.allocate_exact_size(egui::vec2(80.0, 24.0), egui::Sense::click()); super::lazy(&r, true, || "Lazy row".to_string()); });
        assert!(unnamed_clickables(&lazy).is_empty(), "{:?}", clickables(&lazy));
    }
}

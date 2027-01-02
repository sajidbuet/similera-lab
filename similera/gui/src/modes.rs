// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! The switch Write | Simulate | Board | Build in the title bar (2.0.0 phase 9c, DEC-141, the author's choice from pictures): each word arranges the open
//! panes for one kind of work. A mode only moves panes and folds them: every tab that was open stays open (a second view of a document joins its first one).
use crate::docks::{self, Docks, Group, Lay, Side, Slot};
use crate::{docviews, icons::Icon, slot_of, Tab};
use egui_dock::DockState;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Mode { #[default] Write, Simulate, Board, Build }

/// Share of the window's width the left column gets, and of its height the Flow Navigator (above Sources).
pub const LEFT: f32 = 0.17;
/// The browser's navigator has fewer rows (no build steps), so the files get more room there.
pub const NAV: f32 = if crate::web::WEB { 0.5 } else { 0.66 };
/// From this width of the dock area on, Simulate shows the testbench beside the waveform; below it they are tabs of one pane.
pub const TWO_PANES: f32 = 900.0;

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Write, Mode::Simulate, Mode::Board, Mode::Build];
    pub fn name(self) -> &'static str { match self { Mode::Write => "Write", Mode::Simulate => "Simulate", Mode::Board => "Board", Mode::Build => "Build" } }
    pub fn icon(self) -> Icon { match self { Mode::Write => Icon::Pencil, Mode::Simulate => Icon::Wave, Mode::Board => Icon::Board, Mode::Build => Icon::Chip } }
    pub fn tip(self) -> &'static str {
        match self {
            Mode::Write => "Arrange the window for writing: the steps and the files at the left, the editor, the messages below",
            Mode::Simulate => "Arrange the window for simulation: the testbench beside its waveform",
            Mode::Board => "Arrange the window for Board Simulation: the board gets the whole window",
            Mode::Build => "Arrange the window for the build: the steps at the left, the messages, the Hardware pane at the right",
        }
    }
}

/// What the arrangement needs to know: the document in use, the testbench's document, the width of the dock area, whether the right pane is wanted open.
#[derive(Clone, Copy, Debug, Default)]
pub struct Need { pub doc: Option<usize>, pub bench: Option<usize>, pub width: f32, pub right_open: bool }

fn leaf(tabs: Vec<Tab>, want: Option<Tab>) -> Lay<Tab> { let active = want.and_then(|w| tabs.iter().position(|t| *t == w)).unwrap_or(0); Lay::Leaf { tabs, active } }
fn split(horizontal: bool, frac: f32, a: Lay<Tab>, b: Lay<Tab>) -> Lay<Tab> { Lay::Split { horizontal, frac, a: Box::new(a), b: Box::new(b) } }

/// The panes of `dock` and `docks` arranged for `mode`.
pub fn arrange(dock: &DockState<Tab>, docks: &Docks<Tab>, mode: Mode, n: Need) -> (DockState<Tab>, Docks<Tab>) {
    let mut all: Vec<Tab> = docks::snapshot(dock).map(|l| l.tabs()).unwrap_or_default();
    all.extend(dock.iter_all_tabs().map(|(_, t)| *t));
    for s in Side::ALL { all.extend(docks.tabs(s)); }
    let mut central: Vec<Tab> = vec![];
    let mut right = vec![Tab::Properties, Tab::Pins, Tab::Hardware];
    for t in all {
        // a second view of a document joins the first; the Serial Monitor follows the board by itself (`sync_serial_tab`)
        let t = if let Tab::EditorView(i, _) = t { Tab::Editor(i) } else { t };
        if t == Tab::Serial || matches!(slot_of(&t), Some(Side::Left | Side::Bottom)) { continue; }
        let to = if slot_of(&t) == Some(Side::Right) { &mut right } else { &mut central };
        if !to.contains(&t) { to.push(t); }
    }
    let add = |c: &mut Vec<Tab>, t: Tab| if !c.contains(&t) { c.push(t); };
    if let Some(i) = n.doc { add(&mut central, Tab::Editor(i)); }
    let center = match mode {
        Mode::Write | Mode::Build => { if central.is_empty() { central.push(Tab::Welcome); } let want = n.doc.map(Tab::Editor); leaf(central, want) }
        Mode::Board => { add(&mut central, Tab::Board); leaf(central, Some(Tab::Board)) }
        Mode::Simulate => {
            if let Some(i) = n.bench { add(&mut central, Tab::Editor(i)); }
            let result = |t: &Tab| matches!(t, Tab::SimView | Tab::Waveform | Tab::Mem | Tab::Cov | Tab::Cause);
            let (more, text): (Vec<Tab>, Vec<Tab>) = central.into_iter().partition(result);
            let mut waves = vec![Tab::SimView, Tab::Waveform];
            for t in more { add(&mut waves, t); }
            let bench = n.bench.or(n.doc).map(Tab::Editor);
            if text.is_empty() { leaf(waves, Some(Tab::SimView)) }
            else if n.width >= TWO_PANES { split(true, 0.42, leaf(text, bench), leaf(waves, Some(Tab::SimView))) }
            else { let mut one = text; one.extend(waves); leaf(one, Some(Tab::SimView)) }
        }
    };
    let (left_open, output_open, right_open) = match mode { Mode::Write => (true, true, false), Mode::Simulate => (false, true, false), Mode::Board => (false, false, n.right_open), Mode::Build => (true, true, !crate::web::WEB) }; // a browser has no loader, so no Hardware pane there
    let front = if mode == Mode::Build { Tab::Hardware } else { Tab::Properties };
    let mut k = Docks::default();
    let w = if n.width.is_finite() && n.width > 300.0 { n.width } else { 1200.0 };
    let shut = |tabs: Vec<Vec<Tab>>, active: usize, size: f32| Slot { collapsed: true, groups: tabs.into_iter().map(|tabs| Group { tabs, active, size }).collect() };
    let mut lay = center;
    if output_open { lay = split(false, if mode == Mode::Build { 0.45 } else { 0.7 }, lay, leaf(vec![Tab::Output], None)); } else { k.bottom = shut(vec![vec![Tab::Output]], 0, Side::Bottom.default_size()); }
    let at = right.iter().position(|t| *t == front).unwrap_or(0);
    let rw = Side::Right.default_size().min(w * 0.4);
    if right_open { lay = split(true, (1.0 - rw / (w * if left_open { 1.0 - LEFT } else { 1.0 })).clamp(0.4, 0.9), lay, leaf(right, Some(front))); } else { k.right = shut(vec![right], at, rw); }
    if left_open { lay = split(true, LEFT, split(false, NAV, leaf(vec![Tab::Flow], None), leaf(vec![Tab::Sources], None)), lay); }
    else { k.left = shut(vec![vec![Tab::Flow], vec![Tab::Sources]], 0, (w * LEFT).max(200.0)); }
    let mut d = DockState::new(vec![Tab::Flow]);
    docks::edit(&mut d, &mut |_| Some(lay.clone()));
    if let Some(p) = d.find_tab(&match mode { Mode::Board => Tab::Board, Mode::Simulate => Tab::SimView, _ => n.doc.map_or(Tab::Welcome, Tab::Editor) }) { d.set_focused_node_and_surface(p.node_path()); }
    debug_assert!(docviews::validate(&d, &k, usize::MAX).is_ok());
    (d, k)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tabs(d: &DockState<Tab>, k: &Docks<Tab>) -> Vec<Tab> { let mut v = docks::snapshot(d).unwrap().tabs(); for s in Side::ALL { v.extend(k.tabs(s)); } v }
    fn active(d: &DockState<Tab>, t: Tab) -> bool { d.iter_leaves().any(|(_, l)| l.tabs.get(l.active.0) == Some(&t)) }

    /// Every mode after every other: a valid layout, no tab lost, none twice.
    #[test]
    fn a_mode_never_closes_a_tab() {
        let (mut d, mut k) = crate::fresh_layout();
        for t in [Tab::Editor(0), Tab::Editor(1), Tab::EditorView(1, 1), Tab::Bread, Tab::Fsm, Tab::Mem] { d.push_to_focused_leaf(t); }
        let need = Need { doc: Some(0), bench: Some(1), width: 1400.0, right_open: false };
        let start: Vec<Tab> = tabs(&d, &k).into_iter().filter(|t| !matches!(t, Tab::EditorView(..))).collect();
        for a in Mode::ALL { for b in Mode::ALL { for w in [390.0, 1400.0, f32::NAN] {
            for m in [a, b] {
                (d, k) = arrange(&d, &k, m, Need { width: w, ..need });
                docviews::validate(&d, &k, 2).unwrap();
                let now = tabs(&d, &k);
                for t in &start { assert!(now.contains(t), "{m:?} lost {t:?}"); }
            }
        } } }
    }

    #[test]
    fn each_mode_shows_what_its_name_says() {
        let (d, k) = crate::fresh_layout();
        let need = Need { doc: Some(0), bench: Some(1), width: 1400.0, right_open: false };
        let (w, wk) = arrange(&d, &k, Mode::Write, need);
        assert!(active(&w, Tab::Editor(0)) && active(&w, Tab::Flow) && active(&w, Tab::Sources) && active(&w, Tab::Output) && wk.right.collapsed);
        let (s, sk) = arrange(&d, &k, Mode::Simulate, need);
        assert!(active(&s, Tab::Editor(1)) && active(&s, Tab::SimView) && active(&s, Tab::Output) && sk.left.collapsed);
        let (n, _) = arrange(&d, &k, Mode::Simulate, Need { width: 500.0, ..need });
        assert!(active(&n, Tab::SimView) && !active(&n, Tab::Editor(1)), "one pane in a narrow window");
        let (b, bk) = arrange(&d, &k, Mode::Board, need);
        assert!(active(&b, Tab::Board) && b.iter_leaves().count() == 1 && bk.left.collapsed && bk.right.collapsed && bk.bottom.collapsed);
        let (u, _) = arrange(&d, &k, Mode::Build, need);
        assert!(active(&u, Tab::Hardware) && active(&u, Tab::Output) && active(&u, Tab::Flow));
    }

    /// The left column folds to the strip and comes back as one column, the navigator above the files.
    #[test]
    fn the_left_column_comes_back_as_a_column() {
        let (mut d, mut k) = crate::fresh_layout();
        assert!(k.collapse(&mut d, Side::Left, &|t| slot_of(t) == Some(Side::Left), &|l| (if l.tabs.contains(&Tab::Flow) { 0.0 } else { 1.0 }, 240.0)));
        assert!(k.expand(&mut d, Side::Left, &docviews::is_central, 1400.0, (1000.0, 700.0)));
        let Some(Lay::Split { horizontal: true, a, frac, .. }) = docks::snapshot(&d) else { panic!("no left column") };
        assert!(matches!(*a, Lay::Split { horizontal: false, .. }) && a.tabs() == vec![Tab::Flow, Tab::Sources]);
        assert!((frac - 240.0 / 1400.0).abs() < 0.01, "as wide as before: {frac}");
    }
}

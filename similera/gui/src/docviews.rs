// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! GS-15 Split view: the central area (editors, waveform, simulation view, Welcome) can be split into panes. This module holds the operations on the dock tree
//! (split, move to the other pane, merge, close, validate, repair), the rule of the minimum pane widths, and the shared undo history of two views of one file.
//!
//! Every change of the tree goes through `docks::edit` (read the tree into a snapshot, change the snapshot, build a fresh tree), never through egui_dock's own
//! removal, whose `retain_tabs` / `remove_tab` can leave a corrupt tree (see docks.rs). The user can still drag a tab to the edge of a pane (egui_dock does that
//! itself); the shell calls `validate` and `repair` after every frame in which the tree changed shape.
use crate::docks::{self, Docks, Lay};
use crate::Tab;
use eframe::egui;
use egui_dock::{DockState, Node, NodeIndex, Tree};
use std::collections::HashMap;

/// Narrowest useful pane: an editor 300 points, a waveform 240 points. A split is refused when the central area is narrower than twice the minimum of the two kinds.
pub const MIN_EDITOR: f32 = 300.0;
pub const MIN_WAVE: f32 = 240.0;
/// A split of the central area never leaves a pane narrower than this (a post-frame clamp; dragging a tab to an edge is not blocked).
pub const MIN_PANE: f32 = 160.0;
pub const NARROW_TOAST: &str = "The editor area is too narrow to split. Collapse a side pane (Ctrl+B or Ctrl+Alt+B) or widen the window.";

/// The central area: the tabs that are not part of one of the three side panes.
pub fn is_central(t: &Tab) -> bool { matches!(t, Tab::Editor(_) | Tab::EditorView(..) | Tab::Waveform | Tab::SimView | Tab::Schematic | Tab::NetCompare | Tab::Board | Tab::Device | Tab::Fsm | Tab::Mem | Tab::Timing | Tab::Cov | Tab::Welcome | Tab::Readme | Tab::Bread) }
/// The tabs that have "Split right", "Split down" and "Move to other pane" in their context menu (the side-pane kinds and Welcome do not).
pub fn can_split(t: &Tab) -> bool { matches!(t, Tab::Editor(_) | Tab::EditorView(..) | Tab::Waveform | Tab::SimView | Tab::Schematic | Tab::NetCompare | Tab::Board | Tab::Device | Tab::Fsm | Tab::Mem | Tab::Timing | Tab::Cov | Tab::Bread) }
/// The document a source tab shows.
pub fn doc_of(t: &Tab) -> Option<usize> { match t { Tab::Editor(i) | Tab::EditorView(i, _) => Some(*i), _ => None } }
/// Minimum width of a pane that shows `t`.
pub fn min_width(t: &Tab) -> f32 { match t { Tab::Waveform | Tab::SimView | Tab::Schematic | Tab::NetCompare | Tab::Device | Tab::Fsm => MIN_WAVE, _ => MIN_EDITOR } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitErr {
    /// The tab is not one that can be split (a side-pane kind, Welcome).
    NotSplittable,
    /// The central area is narrower than twice the minimum width of the two kinds.
    TooNarrow,
    /// A waveform that is alone in its pane is moved and there is no source file to leave behind.
    NeedsSource,
    /// The tab is not in the layout.
    Missing,
}

impl SplitErr {
    pub fn message(self) -> &'static str {
        match self {
            SplitErr::TooNarrow => NARROW_TOAST,
            SplitErr::NeedsSource => "Open a source file first",
            SplitErr::NotSplittable => "This tab cannot be split",
            SplitErr::Missing => "The tab is not open",
        }
    }
}

/// Number of central panes (leaves with at least one central tab).
pub fn central_leaves(dock: &DockState<Tab>) -> usize { docks::snapshot(dock).map_or(0, |l| l.leaves_with(&is_central)) }

/// Width of the central area: the union of the rectangles of the central leaves as they were drawn (NaN before the first frame).
pub fn central_width(dock: &DockState<Tab>) -> f32 {
    let mut lo = f32::INFINITY; let mut hi = f32::NEG_INFINITY;
    for (_, l) in dock.iter_leaves() {
        if !l.tabs.iter().any(is_central) || !l.rect.is_finite() { continue; }
        lo = lo.min(l.rect.left()); hi = hi.max(l.rect.right());
    }
    if hi > lo { hi - lo } else { f32::NAN }
}

/// Height of the central area (same rule as `central_width`).
pub fn central_height(dock: &DockState<Tab>) -> f32 {
    let mut lo = f32::INFINITY; let mut hi = f32::NEG_INFINITY;
    for (_, l) in dock.iter_leaves() {
        if !l.tabs.iter().any(is_central) || !l.rect.is_finite() { continue; }
        lo = lo.min(l.rect.top()); hi = hi.max(l.rect.bottom());
    }
    if hi > lo { hi - lo } else { f32::NAN }
}

/// `Err(TooNarrow)` when the central area (width in points; NaN = unknown, accepted) cannot hold two panes of the kinds of `a` and `b` side by side.
pub fn check_width(central_w: f32, a: &Tab, b: &Tab) -> Result<(), SplitErr> {
    if central_w.is_finite() && central_w < min_width(a) + min_width(b) { Err(SplitErr::TooNarrow) } else { Ok(()) }
}

/// The smallest view number (1, 2, ...) of document `doc` that no tab uses (the first view is `Editor(doc)`).
pub fn next_view(tabs: &[Tab], doc: usize) -> u8 {
    let used: Vec<u8> = tabs.iter().filter_map(|t| match t { Tab::EditorView(i, n) if *i == doc => Some(*n), _ => None }).collect();
    (1..=u8::MAX).find(|n| !used.contains(n)).unwrap_or(u8::MAX)
}

/// The leaf of `anchor` becomes a split: the old leaf (without `anchor` when `move_it`) and a new leaf with `new_tab`; `filler` takes the place of a moved tab that was
/// alone in its leaf.
fn split_leaf(l: Lay<Tab>, anchor: &Tab, new_tab: Tab, move_it: bool, filler: Option<Tab>, horizontal: bool) -> Lay<Tab> {
    match l {
        Lay::Leaf { tabs, active } if tabs.contains(anchor) => {
            let mut old = tabs;
            let mut oact = active;
            if move_it { old.retain(|t| t != anchor); if old.is_empty() { if let Some(f) = filler { old.push(f); } } }
            if old.is_empty() { return Lay::Leaf { tabs: vec![new_tab], active: 0 }; }
            oact = oact.min(old.len() - 1);
            Lay::Split { horizontal, frac: 0.5, a: Box::new(Lay::Leaf { tabs: old, active: oact }), b: Box::new(Lay::Leaf { tabs: vec![new_tab], active: 0 }) }
        }
        Lay::Split { horizontal: h, frac, a, b } => {
            if a.tabs().contains(anchor) { Lay::Split { horizontal: h, frac, a: Box::new(split_leaf(*a, anchor, new_tab, move_it, filler, horizontal)), b } }
            else { Lay::Split { horizontal: h, frac, a, b: Box::new(split_leaf(*b, anchor, new_tab, move_it, filler, horizontal)) } }
        }
        other => other,
    }
}

fn map_tabs(l: Lay<Tab>, f: &dyn Fn(&Tab) -> Tab) -> Lay<Tab> {
    match l {
        Lay::Leaf { tabs, active } => Lay::Leaf { tabs: tabs.iter().map(|t| f(t)).collect(), active },
        Lay::Split { horizontal, frac, a, b } => Lay::Split { horizontal, frac, a: Box::new(map_tabs(*a, f)), b: Box::new(map_tabs(*b, f)) },
    }
}

/// Drops empty leaves and the splits that only had one side left.
fn prune_empty(l: Lay<Tab>) -> Option<Lay<Tab>> {
    match l {
        Lay::Leaf { tabs, active } => if tabs.is_empty() { None } else { let active = active.min(tabs.len() - 1); Some(Lay::Leaf { tabs, active }) },
        Lay::Split { horizontal, frac, a, b } => match (prune_empty(*a), prune_empty(*b)) {
            (Some(a), Some(b)) => Some(Lay::Split { horizontal, frac, a: Box::new(a), b: Box::new(b) }),
            (Some(x), None) | (None, Some(x)) => Some(x),
            _ => None,
        },
    }
}

/// "Split right" (`horizontal`) or "Split down" on `tab`. A source tab gets a **second view of the same document** in the new pane (`EditorView(doc, n)`, returned); a
/// waveform or simulation tab is **moved** into the new pane (v1 has one waveform view): when it was alone in its pane that pane gets `fallback_doc`'s source, and
/// without one the split is refused (`NeedsSource`). `central_w` is the width of the central area (NaN = unknown); a split to the right is refused below twice the minimum.
pub fn split(dock: &mut DockState<Tab>, tab: Tab, horizontal: bool, central_w: f32, fallback_doc: Option<usize>) -> Result<Tab, SplitErr> {
    if !can_split(&tab) { return Err(SplitErr::NotSplittable); }
    let mut result = Err(SplitErr::Missing);
    docks::edit(dock, &mut |lay| {
        let all = lay.tabs();
        if !all.contains(&tab) { result = Err(SplitErr::Missing); return None; }
        match tab {
            Tab::Editor(i) | Tab::EditorView(i, _) => {
                if horizontal { if let Err(e) = check_width(central_w, &tab, &tab) { result = Err(e); return None; } }
                let new = Tab::EditorView(i, next_view(&all, i));
                result = Ok(new);
                Some(split_leaf(lay, &tab, new, false, None, horizontal))
            }
            _ => {
                let mut lay = lay;
                let alone = matches!(lay.leaf_of(&tab), Some(Lay::Leaf { tabs, .. }) if tabs.iter().all(|t| *t == tab));
                let filler = if alone {
                    let Some(d) = fallback_doc else { result = Err(SplitErr::NeedsSource); return None };
                    Some(if all.contains(&Tab::Editor(d)) { Tab::EditorView(d, next_view(&all, d)) } else { Tab::Editor(d) })
                } else { None };
                if horizontal { if let Err(e) = check_width(central_w, &tab, &Tab::Editor(0)) { result = Err(e); return None; } }
                result = Ok(tab);
                Some(split_leaf(lay, &tab, tab, true, filler, horizontal))
            }
        }
    });
    result
}

/// "Move to other pane": the tab goes to the next central pane in drawing order (the previous one for the last pane). If it was alone in its pane that pane
/// disappears. False when there is no second central pane or the tab is not in a central pane.
pub fn move_to_other(dock: &mut DockState<Tab>, tab: Tab) -> bool {
    docks::edit(dock, &mut |mut lay| {
        let total = lay.leaves_with(&is_central);
        if total < 2 { return None; }
        let k = (0..total).find(|&k| matches!(lay.nth_leaf_with(k, &is_central), Some(Lay::Leaf { tabs, .. }) if tabs.contains(&tab)))?;
        let target = if k + 1 < total { k + 1 } else { k - 1 };
        // the target is found again by its first tab, because the source may disappear and shift the numbering
        let anchor = match lay.nth_leaf_with(target, &is_central) { Some(Lay::Leaf { tabs, .. }) => tabs[0], _ => return None };
        if let Some(Lay::Leaf { tabs, active }) = lay.nth_leaf_with(k, &is_central) { tabs.retain(|t| *t != tab); *active = (*active).min(tabs.len().saturating_sub(1)); }
        if let Some(Lay::Leaf { tabs, active }) = lay.leaf_of(&anchor) { tabs.push(tab); *active = tabs.len() - 1; }
        prune_empty(lay)
    })
}

/// "Split view" off: all central panes become one (the first central pane keeps its place; the tabs of the others follow in drawing order). The second views of a
/// document (`EditorView`) are dropped, since one pane shows a document once. `active` becomes the active tab of the merged pane.
pub fn merge(dock: &mut DockState<Tab>, active: Option<Tab>) -> bool {
    docks::edit(dock, &mut |lay| {
        if lay.leaves_with(&is_central) < 2 { return None; }
        let all = lay.tabs();
        let merged: Vec<Tab> = all.iter().filter(|t| is_central(t) && !matches!(t, Tab::EditorView(..))).copied().collect();
        if merged.is_empty() { return None; }
        let act_ix = active.and_then(|a| merged.iter().position(|t| *t == a)).unwrap_or(0);
        fn go(l: Lay<Tab>, merged: &[Tab], act: usize, done: &mut bool) -> Lay<Tab> {
            match l {
                Lay::Leaf { tabs, active } => {
                    if !tabs.iter().any(is_central) { return Lay::Leaf { tabs, active }; }
                    if !*done {
                        *done = true;
                        let mut keep: Vec<Tab> = tabs.iter().filter(|t| !is_central(t)).copied().collect();
                        let first = keep.len();
                        keep.extend_from_slice(merged);
                        let _ = active;
                        Lay::Leaf { tabs: keep, active: first + act }
                    } else {
                        let tabs: Vec<Tab> = tabs.into_iter().filter(|t| !is_central(t)).collect();
                        Lay::Leaf { tabs, active: 0 }
                    }
                }
                Lay::Split { horizontal, frac, a, b } => { let a = go(*a, merged, act, done); let b = go(*b, merged, act, done); Lay::Split { horizontal, frac, a: Box::new(a), b: Box::new(b) } }
            }
        }
        let mut done = false;
        prune_empty(go(lay, &merged, act_ix, &mut done))
    })
}

/// Closes `tab` (the pane disappears with its last tab). Closing the first view of a document while a second view exists promotes that view to `Editor(doc)`, so
/// the rule "every `EditorView` has its `Editor`" holds. False when the tab is not open or closing it would empty the layout.
pub fn close_tab(dock: &mut DockState<Tab>, tab: Tab) -> bool {
    docks::edit(dock, &mut |lay| {
        let all = lay.tabs();
        if !all.contains(&tab) { return None; }
        let promote = match tab { Tab::Editor(i) => all.iter().copied().find(|t| matches!(t, Tab::EditorView(j, _) if *j == i)), _ => None };
        let lay = match promote { Some(v) => { let Tab::Editor(i) = tab else { unreachable!() }; map_tabs(lay, &|t| if *t == v { Tab::Editor(i) } else { *t }) } None => lay };
        // `Editor(i)` is now the promoted view: remove the original `Editor(i)` tab instead (the leaf that held it)
        let mut lay = lay;
        if promote.is_some() {
            // after the rename two tabs equal `Editor(i)`: drop the first one in drawing order (the original), keep the promoted one
            fn drop_first(l: &mut Lay<Tab>, t: &Tab, done: &mut bool) {
                match l {
                    Lay::Leaf { tabs, active } => { if !*done { if let Some(p) = tabs.iter().position(|x| x == t) { tabs.remove(p); *active = (*active).min(tabs.len().saturating_sub(1)); *done = true; } } }
                    Lay::Split { a, b, .. } => { drop_first(a, t, done); drop_first(b, t, done); }
                }
            }
            let mut done = false; drop_first(&mut lay, &tab, &mut done);
        } else {
            if let Some(Lay::Leaf { tabs, active }) = lay.leaf_of(&tab) { tabs.retain(|t| *t != tab); *active = (*active).min(tabs.len().saturating_sub(1)); }
        }
        prune_empty(lay)
    })
}

/// Where a request to show a document goes (rule R-1; `open_target` decides, `apply_open` does it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenAt {
    /// A view of the document is open: focus this tab.
    Focus(Tab),
    /// No view is open: the document opens as `Editor(doc)` in the pane that holds this tab.
    Pane(Tab),
    /// There is no central pane to choose (the focused leaf takes it).
    Anywhere,
}

/// Rule R-1. (1) If some view of document `doc` is open, that view is focused: the one in the focused pane first, then the view the user works in
/// (`active_view`), then the first in drawing order. (2) Otherwise the document opens in the last-active central pane, the pane that holds `last_central`
/// (the first central pane when that tab is gone). (3) A request never creates a pane.
pub fn open_target(dock: &DockState<Tab>, doc: usize, active_view: (usize, u8), last_central: Option<Tab>) -> OpenAt {
    let views: Vec<(egui_dock::TabPath, Tab)> = dock.iter_all_tabs().filter(|(_, t)| doc_of(t) == Some(doc)).map(|(p, t)| (p, *t)).collect();
    if !views.is_empty() {
        let focused = dock.focused_leaf();
        let num = |t: &Tab| match t { Tab::EditorView(_, n) => *n, _ => 0 };
        let pick = views.iter().find(|(p, _)| Some(p.node_path()) == focused)
            .or_else(|| views.iter().find(|(_, t)| active_view.0 == doc && num(t) == active_view.1))
            .unwrap_or(&views[0]);
        return OpenAt::Focus(pick.1);
    }
    if let Some(c) = last_central.filter(|c| is_central(c) && dock.find_tab(c).is_some()) { return OpenAt::Pane(c); }
    match dock.iter_all_tabs().find(|(_, t)| is_central(t)) { Some((_, t)) => OpenAt::Pane(*t), None => OpenAt::Anywhere }
}

/// Does what `open_target` decided; returns the tab that now shows the document.
pub fn apply_open(dock: &mut DockState<Tab>, doc: usize, at: OpenAt) -> Tab {
    match at {
        OpenAt::Focus(t) => { if let Some(p) = dock.find_tab(&t) { let _ = dock.set_active_tab(p); dock.set_focused_node_and_surface(p.node_path()); } t }
        OpenAt::Pane(anchor) => { if let Some(p) = dock.find_tab(&anchor) { dock.set_focused_node_and_surface(p.node_path()); } dock.push_to_focused_leaf(Tab::Editor(doc)); Tab::Editor(doc) }
        OpenAt::Anywhere => { dock.push_to_focused_leaf(Tab::Editor(doc)); Tab::Editor(doc) }
    }
}

/// Checks the layout after a load or an operation: every tab is reachable from the root, no leaf is empty, no tab appears twice, every `EditorView(i, _)` has a
/// document and an `Editor(i)`, no `Editor(i)` is out of range, and Flow Navigator, Sources and Output are somewhere (open or folded).
pub fn validate(dock: &DockState<Tab>, docks: &Docks<Tab>, ndocs: usize) -> Result<(), String> {
    let Some(lay) = docks::snapshot(dock) else { return Err("the layout is empty".into()) };
    let reach = lay.tabs();
    let mut total = 0usize;
    for n in dock.main_surface().iter() { if let Node::Leaf(l) = n { if l.tabs.is_empty() { return Err("an empty pane".into()); } total += l.tabs.len(); } }
    if total != reach.len() { return Err(format!("{} tab(s) are not reachable from the root", total - reach.len().min(total))); }
    for (k, t) in reach.iter().enumerate() { if reach[..k].contains(t) { return Err("a tab appears twice".into()); } }
    for t in &reach {
        match *t {
            Tab::EditorView(i, _) => { if i >= ndocs { return Err("a view of a missing document".into()); } if !reach.contains(&Tab::Editor(i)) { return Err("a second view without its first view".into()); } }
            Tab::Editor(i) => if i >= ndocs { return Err("an editor of a missing document".into()); },
            _ => {}
        }
    }
    for need in [Tab::Flow, Tab::Sources, Tab::Output] { if !reach.contains(&need) && docks.holder(&need).is_none() { return Err("a required pane is missing".into()); } }
    Ok(())
}

/// Removes what `validate` cannot accept and can be dropped without a loss: views of missing documents, views without their `Editor`, editors of missing documents.
/// True when something was removed.
pub fn repair(dock: &mut DockState<Tab>, ndocs: usize) -> bool {
    let Some(lay) = docks::snapshot(dock) else { return false };
    let all = lay.tabs();
    let bad = |t: &Tab| match *t {
        Tab::EditorView(i, _) => i >= ndocs || !all.contains(&Tab::Editor(i)),
        Tab::Editor(i) => i >= ndocs,
        _ => false,
    };
    if !all.iter().any(|t| bad(t)) { return false; }
    docks::remove_tabs(dock, &bad);
    true
}

fn central_in(tree: &Tree<Tab>, n: NodeIndex) -> bool {
    if n.0 >= tree.len() { return false; }
    match &tree[n] {
        Node::Leaf(l) => l.tabs.iter().any(is_central),
        Node::Horizontal(_) | Node::Vertical(_) => central_in(tree, n.left()) || central_in(tree, n.right()),
        Node::Empty => false,
    }
}

/// Post-frame pass: a split between two parts that both hold central tabs never leaves one part narrower than `MIN_PANE` (when the split is wide enough for two).
/// Uses the rectangles of the last frame. True when a fraction was changed.
pub fn clamp_central_fractions(dock: &mut DockState<Tab>) -> bool {
    let tree = dock.main_surface_mut();
    let mut fix: Vec<(NodeIndex, f32)> = vec![];
    for k in 0..tree.len() {
        let n = NodeIndex(k);
        let (s, horizontal) = match &tree[n] { Node::Horizontal(s) => (s, true), Node::Vertical(s) => (s, false), _ => continue };
        if !s.rect.is_finite() || !central_in(tree, n.left()) || !central_in(tree, n.right()) { continue; }
        let extent = if horizontal { s.rect.width() } else { s.rect.height() };
        if !(extent > 2.0 * MIN_PANE) { continue; }
        let lo = MIN_PANE / extent;
        let f = s.fraction.clamp(lo, 1.0 - lo);
        if (f - s.fraction).abs() > 1e-4 { fix.push((n, f)); }
    }
    let changed = !fix.is_empty();
    for (n, f) in fix { if let Node::Horizontal(s) | Node::Vertical(s) = &mut tree[n] { s.fraction = f; } }
    changed
}

/// The shared undo history of a document that is shown in two views. egui keeps the history of a `TextEdit` in the state of its widget, so each view has its own;
/// the text is shared, so an undo in the second view would restore a snapshot older than the edits made in the first one. `claim` moves the history to the view
/// the user works in (when that is another view than the last one), so there is always one history per document and Ctrl+Z / Ctrl+Y act on it from either view.
/// The copy happens only when the working view changes, not every frame.
#[derive(Default)]
pub struct UndoShare { owner: HashMap<usize, egui::Id> }

impl UndoShare {
    /// The view with widget id `id` of document `doc` is the one being worked in: it takes over the history of the previous owner.
    pub fn claim(&mut self, ctx: &egui::Context, doc: usize, id: egui::Id) {
        let prev = self.owner.insert(doc, id);
        if let Some(p) = prev {
            if p != id {
                if let Some(src) = egui::TextEdit::load_state(ctx, p) {
                    let u = src.undoer();
                    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
                    st.set_undoer(u);
                    st.store(ctx, id);
                }
            }
        }
    }
    /// The document's text was replaced from outside (a project was opened): the history is not valid any more.
    pub fn forget_all(&mut self) { self.owner.clear(); }
    /// Document `gone` left the list: the numbers after it move down by one; `moved` gives the new widget id of a view.
    pub fn doc_removed(&mut self, gone: usize, moved: &dyn Fn(egui::Id) -> egui::Id) {
        self.owner = self.owner.drain().filter(|x| x.0 != gone).map(|(d, id)| (if d > gone { d - 1 } else { d }, moved(id))).collect();
    }
    pub fn owner_of(&self, doc: usize) -> Option<egui::Id> { self.owner.get(&doc).copied() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    fn base() -> DockState<Tab> { crate::layout() }
    fn centrals(d: &DockState<Tab>) -> Vec<Vec<Tab>> { d.iter_leaves().map(|(_, l)| l.tabs.iter().copied().filter(is_central).collect::<Vec<_>>()).filter(|v| !v.is_empty()).collect() }
    fn with_editor() -> DockState<Tab> { let mut d = base(); let p = d.find_tab(&Tab::Welcome).unwrap(); d.set_focused_node_and_surface(p.node_path()); d.push_to_focused_leaf(Tab::Editor(0)); d }
    fn nodes(d: &DockState<Tab>) -> usize { d.main_surface().iter().filter(|n| !matches!(n, Node::Empty)).count() }

    #[test]
    fn split_creates_two_central_leaves() {
        let mut d = with_editor();
        let before = nodes(&d);
        let new = split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert_eq!(new, Tab::EditorView(0, 1));
        let c = centrals(&d);
        assert_eq!(c.len(), 2, "two central leaves: {c:?}");
        assert!(c[0].contains(&Tab::Editor(0)) && c[1] == vec![Tab::EditorView(0, 1)]);
        assert_eq!(nodes(&d), before + 2, "one leaf became a split with two leaves");
        assert!(validate(&d, &Docks::default(), 1).is_ok(), "{:?}", validate(&d, &Docks::default(), 1));
        // a second split of the same document gets the next view number
        let n2 = split(&mut d, Tab::Editor(0), false, f32::NAN, None).unwrap();
        assert_eq!(n2, Tab::EditorView(0, 2));
        assert!(validate(&d, &Docks::default(), 1).is_ok());
        assert_eq!(central_leaves(&d), 3);
    }

    #[test]
    fn closing_the_last_tab_of_a_pane_removes_the_pane() {
        let mut d = with_editor();
        let base_nodes = nodes(&d);
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert!(close_tab(&mut d, Tab::EditorView(0, 1)));
        assert_eq!(central_leaves(&d), 1);
        assert_eq!(nodes(&d), base_nodes, "same node count as before the split");
        assert!(validate(&d, &Docks::default(), 1).is_ok());
        // closing the first view first: the second view is promoted to Editor(0)
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert!(close_tab(&mut d, Tab::Editor(0)));
        assert!(d.find_tab(&Tab::Editor(0)).is_some() && d.find_tab(&Tab::EditorView(0, 1)).is_none());
        assert_eq!(central_leaves(&d), 2, "the other pane stays: it holds Welcome and the waveform");
        assert!(validate(&d, &Docks::default(), 1).is_ok());
        // three levels: split down inside the right pane, then close
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        split(&mut d, Tab::EditorView(0, 1), false, f32::NAN, None).unwrap();
        assert_eq!(central_leaves(&d), 3);
        assert!(close_tab(&mut d, Tab::EditorView(0, 2)));
        assert!(close_tab(&mut d, Tab::EditorView(0, 1)));
        assert_eq!(central_leaves(&d), 1);
        assert_eq!(nodes(&d), base_nodes);
        assert!(validate(&d, &Docks::default(), 1).is_ok());
    }

    #[test]
    fn a_waveform_is_moved_by_a_split_and_the_pane_it_left_gets_a_source() {
        // the waveform alone in its pane: refused without a source, else the old pane gets the source
        let mut d = DockState::new(vec![Tab::Waveform]);
        { let s = d.main_surface_mut(); let [c, _] = s.split_left(NodeIndex::root(), 0.2, vec![Tab::Flow]); let [c, _] = s.split_left(c, 0.2, vec![Tab::Sources]); s.split_below(c, 0.6, vec![Tab::Output]); }
        assert_eq!(split(&mut d.clone(), Tab::Waveform, true, f32::NAN, None), Err(SplitErr::NeedsSource));
        let t = split(&mut d, Tab::Waveform, true, f32::NAN, Some(0)).unwrap();
        assert_eq!(t, Tab::Waveform);
        let c = centrals(&d);
        assert_eq!(c, vec![vec![Tab::Editor(0)], vec![Tab::Waveform]]);
        assert!(validate(&d, &Docks::default(), 1).is_ok());
        // with other tabs in its pane the waveform simply moves out
        let mut d = with_editor();
        split(&mut d, Tab::Waveform, true, f32::NAN, None).unwrap();
        let c = centrals(&d);
        assert_eq!(c.len(), 2);
        assert!(c[1] == vec![Tab::Waveform] && c[0].contains(&Tab::Editor(0)));
    }

    #[test]
    fn move_to_other_pane_and_merge() {
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert!(move_to_other(&mut d, Tab::Welcome));
        let c = centrals(&d);
        assert!(c[1].contains(&Tab::Welcome) && !c[0].contains(&Tab::Welcome));
        // Welcome goes back (the last pane's other pane is the previous one), then the lone view moves: its pane disappears
        assert!(move_to_other(&mut d, Tab::Welcome));
        assert!(centrals(&d)[0].contains(&Tab::Welcome) && centrals(&d)[1] == vec![Tab::EditorView(0, 1)]);
        assert!(move_to_other(&mut d, Tab::EditorView(0, 1)));
        assert_eq!(central_leaves(&d), 1);
        assert!(!move_to_other(&mut d, Tab::Welcome), "no second pane");
        // merge: all central tabs in one pane, second views dropped
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        split(&mut d, Tab::Waveform, false, f32::NAN, None).unwrap();
        assert!(central_leaves(&d) >= 3);
        assert!(merge(&mut d, Some(Tab::Editor(0))));
        assert_eq!(central_leaves(&d), 1);
        assert!(d.find_tab(&Tab::EditorView(0, 1)).is_none() && d.find_tab(&Tab::Editor(0)).is_some() && d.find_tab(&Tab::Waveform).is_some());
        let l = d.iter_leaves().find(|(_, l)| l.tabs.contains(&Tab::Editor(0))).unwrap().1;
        assert_eq!(l.tabs[l.active.0], Tab::Editor(0), "the active tab is the one asked for");
        assert!(validate(&d, &Docks::default(), 1).is_ok());
    }

    fn focus(d: &mut DockState<Tab>, t: Tab) { let p = d.find_tab(&t).unwrap(); d.set_focused_node_and_surface(p.node_path()); }

    #[test]
    fn open_rule_r1() {
        // (1) a document visible only in the right pane: the request focuses that view and creates no pane
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert!(close_tab(&mut d, Tab::Editor(0)), "the second view is promoted to Editor(0) and stays in the right pane");
        assert_eq!(centrals(&d).len(), 2);
        focus(&mut d, Tab::Welcome);
        let at = open_target(&d, 0, (0, 0), Some(Tab::Welcome));
        assert_eq!(at, OpenAt::Focus(Tab::Editor(0)));
        assert_eq!(apply_open(&mut d, 0, at), Tab::Editor(0));
        assert_eq!(central_leaves(&d), 2, "no pane created");
        assert_eq!(d.focused_leaf().and_then(|np| d.leaf(np).ok().map(|l| l.tabs.contains(&Tab::Editor(0)))), Some(true), "the pane of the view has the focus");
        // (2) a document that is not open opens in the last-active central pane (the left one: Welcome was the last tab used there)
        let at = open_target(&d, 1, (0, 0), Some(Tab::Welcome));
        assert_eq!(at, OpenAt::Pane(Tab::Welcome));
        assert_eq!(apply_open(&mut d, 1, at), Tab::Editor(1));
        let c = centrals(&d);
        assert!(c[0].contains(&Tab::Editor(1)) && !c[1].contains(&Tab::Editor(1)), "{c:?}");
        assert_eq!(central_leaves(&d), 2, "no pane created");
        // the last-active tab is gone (or is not a central tab): the first central pane takes it
        let first = *d.iter_all_tabs().map(|(_, t)| t).find(|t| is_central(t)).unwrap();
        assert_eq!(open_target(&d, 2, (1, 0), Some(Tab::EditorView(7, 1))), OpenAt::Pane(first));
        assert_eq!(open_target(&d, 2, (1, 0), Some(Tab::Hardware)), OpenAt::Pane(first));
        assert_eq!(open_target(&d, 2, (1, 0), None), OpenAt::Pane(first));
        // (3) with the document open in both panes: the focused pane first, then the view the user works in, then the first
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        focus(&mut d, Tab::EditorView(0, 1));
        assert_eq!(open_target(&d, 0, (0, 0), None), OpenAt::Focus(Tab::EditorView(0, 1)));
        focus(&mut d, Tab::Editor(0));
        assert_eq!(open_target(&d, 0, (0, 1), None), OpenAt::Focus(Tab::Editor(0)));
        focus(&mut d, Tab::Flow);
        assert_eq!(open_target(&d, 0, (0, 1), None), OpenAt::Focus(Tab::EditorView(0, 1)), "the focus is in a side pane: the view the user works in");
        assert_eq!(open_target(&d, 0, (3, 0), None), OpenAt::Focus(Tab::Editor(0)), "else the first");
    }

    #[test]
    fn side_pane_kinds_stay_out_of_the_split_menu() {
        for t in [Tab::Flow, Tab::Sources, Tab::Properties, Tab::Pins, Tab::Hardware, Tab::Output, Tab::Welcome] {
            assert!(!can_split(&t), "{t:?}");
            let mut d = base();
            assert_eq!(split(&mut d, t, true, f32::NAN, None), Err(SplitErr::NotSplittable));
        }
        for t in [Tab::Editor(3), Tab::EditorView(3, 1), Tab::Waveform, Tab::SimView] { assert!(can_split(&t)); }
    }

    #[test]
    fn narrow_window_rule() {
        let mut d = with_editor();
        assert_eq!(split(&mut d, Tab::Editor(0), true, 500.0, None), Err(SplitErr::TooNarrow));
        assert_eq!(SplitErr::TooNarrow.message(), NARROW_TOAST);
        assert!(NARROW_TOAST.contains("Ctrl+B") && NARROW_TOAST.contains("Ctrl+Alt+B"));
        assert_eq!(central_leaves(&d), 1, "refused: nothing changed");
        assert!(split(&mut d, Tab::Editor(0), true, 700.0, None).is_ok());
        // a source and a waveform need 300 + 240
        let mut d = with_editor();
        assert_eq!(split(&mut d, Tab::Waveform, true, 500.0, None), Err(SplitErr::TooNarrow));
        assert!(split(&mut d, Tab::Waveform, true, 560.0, None).is_ok());
        // split down is not blocked by the width
        let mut d = with_editor();
        assert!(split(&mut d, Tab::Editor(0), false, 300.0, None).is_ok());
    }

    #[test]
    fn dragged_panes_are_clamped_to_the_minimum_width() {
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        // pretend a frame drew the tree: the central split is 800 wide and has been dragged to 5 %
        let tree = d.main_surface_mut();
        let mut hit = 0;
        for k in 0..tree.len() {
            let n = NodeIndex(k);
            let central_split = matches!(&tree[n], Node::Horizontal(_)) && central_in(tree, n.left()) && central_in(tree, n.right());
            if central_split { if let Node::Horizontal(s) = &mut tree[n] { s.rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 500.0)); s.fraction = 0.05; hit += 1; } }
        }
        assert_eq!(hit, 1);
        assert!(clamp_central_fractions(&mut d));
        let f = d.main_surface().iter().find_map(|n| match n { Node::Horizontal(s) if s.rect.width() == 800.0 => Some(s.fraction), _ => None }).unwrap();
        assert!((f - 160.0 / 800.0).abs() < 1e-4, "{f}");
        assert!(!clamp_central_fractions(&mut d), "stable");
        // a split that is too small for two panes is left alone
        let mut d2 = with_editor();
        split(&mut d2, Tab::Editor(0), true, f32::NAN, None).unwrap();
        for n in d2.main_surface_mut().iter_mut() { if let Node::Horizontal(s) = n { s.rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(300.0, 500.0)); s.fraction = 0.05; } }
        assert!(!clamp_central_fractions(&mut d2));
    }

    #[test]
    fn validate_finds_what_it_must_and_repair_fixes_orphans() {
        let k = Docks::default();
        let mut d = with_editor();
        assert!(validate(&d, &k, 1).is_ok());
        assert!(validate(&d, &k, 0).is_err(), "Editor(0) of a project without documents");
        // a view without its first view
        let mut orphan = base();
        let p = orphan.find_tab(&Tab::Welcome).unwrap(); orphan.set_focused_node_and_surface(p.node_path()); orphan.push_to_focused_leaf(Tab::EditorView(0, 1));
        assert!(validate(&orphan, &k, 1).is_err());
        assert!(repair(&mut orphan, 1));
        assert!(orphan.find_tab(&Tab::EditorView(0, 1)).is_none() && validate(&orphan, &k, 1).is_ok());
        // a view of a document that does not exist any more
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        assert!(repair(&mut d, 0));
        assert!(d.find_tab(&Tab::Editor(0)).is_none() && d.find_tab(&Tab::EditorView(0, 1)).is_none() && validate(&d, &k, 0).is_ok());
        // a duplicate tab
        let mut dup = base(); dup.push_to_first_leaf(Tab::Welcome);
        assert!(validate(&dup, &k, 1).is_err());
        // the three side panes are required, open or folded
        let mut no_out = base(); docks::remove_tabs(&mut no_out, &|t| *t == Tab::Output);
        assert!(validate(&no_out, &k, 1).is_err());
    }

    #[test]
    fn collapse_and_expand_keep_a_split_and_the_centre_stays_together() {
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        let mut k: Docks<Tab> = Docks::default();
        fn central_frac(l: &Lay<Tab>) -> Option<f32> {
            match l {
                Lay::Split { frac, a, b, .. } => {
                    if a.leaves_with(&is_central) == 1 && b.leaves_with(&is_central) == 1 && a.tabs().iter().all(is_central) && b.tabs().iter().all(is_central) { Some(*frac) }
                    else { central_frac(a).or_else(|| central_frac(b)) }
                }
                _ => None,
            }
        }
        // the author drags the divider of the two central panes to 0.35
        for n in d.main_surface_mut().iter_mut() { if let Node::Horizontal(s) = n { if s.fraction == 0.5 { s.fraction = 0.35; } } }
        let f0 = central_frac(&docks::snapshot(&d).unwrap()).unwrap();
        assert!((f0 - 0.35).abs() < 1e-4, "{f0}");
        let member = |side: docks::Side| move |t: &Tab| crate::slot_of(t) == Some(side);
        let measure = |l: &egui_dock::LeafNode<Tab>| (l.rect.min.x, l.rect.width());
        for side in docks::Side::ALL { assert!(k.collapse(&mut d, side, &member(side), &measure)); }
        assert_eq!(central_leaves(&d), 2, "the split survives the collapse of the three panes");
        for side in [docks::Side::Left, docks::Side::Right, docks::Side::Bottom] { assert!(k.expand(&mut d, side, &is_central, 1400.0, (900.0, 600.0))); }
        assert_eq!(central_leaves(&d), 2);
        assert!(validate(&d, &k, 1).is_ok(), "{:?}", validate(&d, &k, 1));
        let f1 = central_frac(&docks::snapshot(&d).unwrap()).unwrap();
        assert!((f0 - f1).abs() < 0.01, "the divider of the central panes stays where it was: {f0} against {f1}");
        // the right and bottom panes are next to the whole central area: both central leaves stay siblings under one node
        let lay = docks::snapshot(&d).unwrap();
        fn central_pair_under_one_split(l: &Lay<Tab>) -> bool {
            match l {
                Lay::Split { a, b, .. } => {
                    let both = |x: &Lay<Tab>| x.leaves_with(&is_central) == 2;
                    let direct = a.leaves_with(&is_central) == 1 && b.leaves_with(&is_central) == 1 && a.tabs().iter().all(is_central) && b.tabs().iter().all(is_central);
                    direct || (both(a) && central_pair_under_one_split(a)) || (both(b) && central_pair_under_one_split(b))
                }
                _ => false,
            }
        }
        assert!(central_pair_under_one_split(&lay), "{lay:?}");
    }

    #[test]
    fn layout_round_trip_with_a_split_and_old_files_load() {
        let mut d = with_editor();
        split(&mut d, Tab::Editor(0), true, f32::NAN, None).unwrap();
        let s = docks::Saved { dock: d.clone(), docks: Docks::default(), project: "C:/work/p1".into(), mode: Default::default() };
        // egui_dock leaves hold infinite rectangles before the first frame; JSON writes them as null (the application saves only after a frame has drawn)
        fn finite(v: &mut serde_json::Value) { match v { serde_json::Value::Array(a) => for x in a { if x.is_null() { *x = serde_json::json!(0.0); } else { finite(x); } }, serde_json::Value::Object(o) => for (k, x) in o { if x.is_null() && (k == "x" || k == "y") { *x = serde_json::json!(0.0); } else { finite(x); } }, _ => {} } }
        let fix = |j: String| -> String { let mut v: serde_json::Value = serde_json::from_str(&j).unwrap(); finite(&mut v); v.to_string() };
        let j = fix(serde_json::to_string(&s).unwrap());
        let back: docks::Saved<Tab> = serde_json::from_str(&j).unwrap();
        assert_eq!(back.project, "C:/work/p1");
        assert_eq!(centrals(&back.dock), centrals(&d));
        assert!(validate(&back.dock, &back.docks, 1).is_ok());
        // a file written before GS-15 has no project key
        let bare = fix(serde_json::to_string(&base()).unwrap());
        let old = format!("{{\"dock\":{bare}}}");
        let o: docks::Saved<Tab> = serde_json::from_str(&old).unwrap();
        assert_eq!(o.project, "");
        // corrupt JSON does not parse (the caller falls back to the default layout)
        assert!(serde_json::from_str::<docks::Saved<Tab>>("{\"dock\": [").is_err());
    }

    #[test]
    fn the_focus_border_has_enough_contrast_in_every_builtin_theme() {
        let mut n = 0;
        for t in crate::theme::all_themes().into_iter().filter(|t| !t.user) {
            let p = crate::theme::palette_by_id(t.id);
            let c = crate::theme::contrast(p.accent, p.editor);
            assert!(c >= 3.0, "{}: accent {:.2}:1 against the editor background", t.id, c);
            n += 1;
        }
        assert_eq!(n, 11);
    }

    // ---- the shared undo history (two TextEdits on one text) ----
    struct H { ctx: egui::Context, t: f64 }
    impl H {
        fn new() -> H { H { ctx: egui::Context::default(), t: 0.0 } }
        /// One frame with two views of `text`; `events` are injected at its start; `focus` is the view that asks for the keyboard focus.
        fn frame(&mut self, share: &mut UndoShare, text: &mut String, events: Vec<Event>, focus: Option<egui::Id>, claim: Option<egui::Id>) {
            self.t += 0.5;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 500.0)));
            raw.time = Some(self.t);
            raw.focused = true;
            raw.events = events;
            let (a, b) = (egui::Id::new(("ed", 0usize)), egui::Id::new(("ed", 0usize, 1u8)));
            self.ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                if let Some(f) = focus { ctx.memory_mut(|m| m.request_focus(f)); }
                if let Some(c) = claim { share.claim(&ctx, 0, c); }
                egui::Panel::left("pa").show(ui, |ui| { ui.add(egui::TextEdit::multiline(&mut *text).id(a)); });
                egui::CentralPanel::default().show(ui, |ui| { ui.add(egui::TextEdit::multiline(&mut *text).id(b)); });
            });
        }
    }
    fn typed(s: &str) -> Vec<Event> { vec![Event::Text(s.into())] }
    fn key(k: Key, m: Modifiers) -> Vec<Event> { vec![Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: m }, Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: m }] }

    #[test]
    fn views_of_one_file_share_text_and_undo() {
        let (a, b) = (egui::Id::new(("ed", 0usize)), egui::Id::new(("ed", 0usize, 1u8)));
        let mut h = H::new(); let mut share = UndoShare::default();
        let mut text = String::from("one");
        // frames to settle, focus view A and type
        h.frame(&mut share, &mut text, vec![], Some(a), Some(a)); h.frame(&mut share, &mut text, vec![], None, Some(a));
        h.frame(&mut share, &mut text, typed("X"), None, Some(a)); h.frame(&mut share, &mut text, vec![], None, Some(a));
        assert!(text.contains('X'), "typing in view A changed the shared text: {text:?}");
        let after_a = text.clone();
        // the user moves to view B (it claims the history), types there
        h.frame(&mut share, &mut text, vec![], Some(b), Some(b)); h.frame(&mut share, &mut text, vec![], None, Some(b));
        h.frame(&mut share, &mut text, typed("Y"), None, Some(b)); h.frame(&mut share, &mut text, vec![], None, Some(b));
        assert!(text.contains('Y') && text.contains('X'), "{text:?}");
        // Ctrl+Z in view B: the text from before B's edit (it still has A's X), not an older snapshot
        h.frame(&mut share, &mut text, key(Key::Z, Modifiers::COMMAND), None, Some(b)); h.frame(&mut share, &mut text, vec![], None, Some(b));
        assert_eq!(text, after_a, "undo in B restores the text from before B's edit, which includes A's edit");
        // Ctrl+Z again: back to the text before A's edit
        h.frame(&mut share, &mut text, key(Key::Z, Modifiers::COMMAND), None, Some(b)); h.frame(&mut share, &mut text, vec![], None, Some(b));
        assert_eq!(text, "one", "the second undo reaches the original text");
        // redo
        h.frame(&mut share, &mut text, key(Key::Y, Modifiers::COMMAND), None, Some(b)); h.frame(&mut share, &mut text, vec![], None, Some(b));
        assert_eq!(text, after_a, "redo");
        assert_eq!(share.owner_of(0), Some(b));
    }
}

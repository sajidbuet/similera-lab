// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! Collapsible docks: the left pane (Flow Navigator, Sources), the right pane (Properties, Pin Assignment, Hardware) and the bottom Output pane can be folded into
//! a slim strip at their edge of the window. The strip shows the pane titles (rotated on the side strips, horizontal on the bottom one); a click on a title opens the
//! pane as a temporary overlay, a double-click (or the chevron on the strip, or the shortcut) docks it again.
//!
//! How: the tabs of a pane are taken out of the egui_dock tree (`DockState::retain_tabs`, which also removes the emptied leaves) and kept here, with the size
//! they had; expanding splits them in again at the same edge with that size. egui_dock itself is not modified and never sees a hidden pane, which is the least
//! fragile way to do it (there is no "zero width leaf"). The persisted form is `Saved` (layout3.json): the dock tree and these slots.
use eframe::egui::{self, epaint::TextShape, pos2, vec2, Color32, CursorIcon, FontId, Rect, Sense, Stroke, Ui};
use egui_dock::{DockState, LeafNode, Node, NodeIndex, SurfaceIndex, TabIndex, Tree};
use serde::{Deserialize, Serialize};

/// Thickness of a collapsed strip in points.
pub const STRIP: f32 = 26.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Side { Left, Right, Bottom }

impl Side {
    pub const ALL: [Side; 3] = [Side::Left, Side::Right, Side::Bottom];
    pub fn name(self) -> &'static str { match self { Side::Left => "left", Side::Right => "right", Side::Bottom => "bottom" } }
    /// Size (points) used when a pane was never measured.
    pub fn default_size(self) -> f32 { match self { Side::Left => 220.0, Side::Right => 420.0, Side::Bottom => 260.0 } }
}

/// Tabs that shared one leaf when the pane was collapsed, the active one, and the size of the leaf along the collapse axis (width, or height for the bottom pane).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Group<T> { pub tabs: Vec<T>, pub active: usize, pub size: f32 }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Slot<T> { pub collapsed: bool, pub groups: Vec<Group<T>> }

impl<T> Default for Slot<T> { fn default() -> Self { Slot { collapsed: false, groups: vec![] } } }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Docks<T> { pub left: Slot<T>, pub right: Slot<T>, pub bottom: Slot<T> }

impl<T> Default for Docks<T> { fn default() -> Self { Docks { left: Slot::default(), right: Slot::default(), bottom: Slot::default() } } }

/// What layout3.json holds: the dock tree and the collapsed panes, and (GS-15) the project directory the layout was saved for: a layout saved for another
/// project does not keep its editor tabs or the split of the central area (`#[serde(default)]`: a file without the key loads as before).
#[derive(Clone, Serialize, Deserialize)]
pub struct Saved<T> { pub dock: DockState<T>, #[serde(default = "Docks::default")] pub docks: Docks<T>, #[serde(default)] pub project: String, /** the mode of the title bar the layout was arranged for */ #[serde(default)] pub mode: crate::modes::Mode }

/// A snapshot of a dock tree, used to rebuild it. egui_dock 0.23's own removal (`retain_tabs`, `remove_tab`) can leave a corrupt tree when the node that survives
/// is itself a split (its `balance` swaps a node with its sibling without moving the sibling's children); rebuilding the tree from a snapshot never does.
/// `frac` is the share of `a` (the left or the upper part).
#[derive(Clone, Debug, PartialEq)]
pub enum Lay<T> { Leaf { tabs: Vec<T>, active: usize }, Split { horizontal: bool, frac: f32, a: Box<Lay<T>>, b: Box<Lay<T>> } }

impl<T: Clone + PartialEq> Lay<T> {
    /// Every tab, leaf by leaf in drawing order (left or upper part first).
    pub fn tabs(&self) -> Vec<T> { match self { Lay::Leaf { tabs, .. } => tabs.clone(), Lay::Split { a, b, .. } => { let mut v = a.tabs(); v.extend(b.tabs()); v } } }
    /// Number of leaves that hold at least one tab for which `pred` is true.
    pub fn leaves_with(&self, pred: &dyn Fn(&T) -> bool) -> usize {
        match self { Lay::Leaf { tabs, .. } => tabs.iter().any(|t| pred(t)) as usize, Lay::Split { a, b, .. } => a.leaves_with(pred) + b.leaves_with(pred) }
    }
    /// The leaf that holds `tab`.
    pub fn leaf_of(&mut self, tab: &T) -> Option<&mut Lay<T>> {
        let here = matches!(self, Lay::Leaf { tabs, .. } if tabs.contains(tab));
        if here { return Some(self); }
        match self { Lay::Split { a, b, .. } => if a.tabs().contains(tab) { a.leaf_of(tab) } else { b.leaf_of(tab) }, _ => None }
    }
    /// The `k`-th leaf (drawing order) that holds a tab for which `pred` is true.
    pub fn nth_leaf_with(&mut self, k: usize, pred: &dyn Fn(&T) -> bool) -> Option<&mut Lay<T>> {
        let here = matches!(self, Lay::Leaf { tabs, .. } if k == 0 && tabs.iter().any(|t| pred(t)));
        if here { return Some(self); }
        match self { Lay::Split { a, b, .. } => { let na = a.leaves_with(pred); if k < na { a.nth_leaf_with(k, pred) } else { b.nth_leaf_with(k - na, pred) } } _ => None }
    }
}

fn read<T: Clone>(tree: &Tree<T>, n: NodeIndex) -> Option<Lay<T>> {
    match &tree[n] {
        Node::Leaf(l) => if l.tabs.is_empty() { None } else { Some(Lay::Leaf { tabs: l.tabs.clone(), active: l.active.0 }) },
        Node::Horizontal(s) | Node::Vertical(s) => {
            let horizontal = matches!(tree[n], Node::Horizontal(_));
            match (read(tree, n.left()), read(tree, n.right())) {
                (Some(a), Some(b)) => Some(Lay::Split { horizontal, frac: s.fraction.clamp(0.02, 0.98), a: Box::new(a), b: Box::new(b) }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                _ => None,
            }
        }
        Node::Empty => None,
    }
}

fn prune<T: Clone + PartialEq>(l: Lay<T>, drop: &dyn Fn(&T) -> bool) -> Option<Lay<T>> {
    match l {
        Lay::Leaf { tabs, active } => {
            let act = tabs.get(active).cloned();
            let tabs: Vec<T> = tabs.into_iter().filter(|t| !drop(t)).collect();
            if tabs.is_empty() { return None; }
            let active = act.and_then(|a| tabs.iter().position(|x| *x == a)).unwrap_or(0);
            Some(Lay::Leaf { tabs, active })
        }
        Lay::Split { horizontal, frac, a, b } => match (prune(*a, drop), prune(*b, drop)) {
            (Some(a), Some(b)) => Some(Lay::Split { horizontal, frac, a: Box::new(a), b: Box::new(b) }),
            (Some(x), None) | (None, Some(x)) => Some(x),
            _ => None,
        },
    }
}

fn first_tab<T>(l: &Lay<T>) -> &T { match l { Lay::Leaf { tabs, .. } => &tabs[0], Lay::Split { a, .. } => first_tab(a) } }

/// Builds `l` into `tree` at `node`, which must currently be a leaf (its tabs are placeholders and are overwritten).
fn build<T: Clone>(tree: &mut Tree<T>, node: NodeIndex, l: &Lay<T>) {
    match l {
        Lay::Leaf { tabs, active } => { if let Node::Leaf(leaf) = &mut tree[node] { leaf.tabs = tabs.clone(); leaf.active = TabIndex((*active).min(tabs.len() - 1)); } }
        Lay::Split { horizontal, frac, a, b } => {
            let probe = vec![first_tab(b).clone()];
            let [old, new] = if *horizontal { tree.split_right(node, *frac, probe) } else { tree.split_below(node, *frac, probe) };
            build(tree, old, a);
            build(tree, new, b);
        }
    }
}

/// Removes every tab for which `drop` is true from the main surface (the floating windows' tabs are moved into the main tree) by rebuilding the tree; empty leaves vanish and a
/// split with one empty side is replaced by the other side. If every tab would go, the dock is left unchanged.
pub fn remove_tabs<T: Clone + PartialEq>(dock: &mut DockState<T>, drop: &dyn Fn(&T) -> bool) {
    edit(dock, &mut |root| prune(root, drop));
}

/// The main surface as a snapshot (`None` for an empty or unreadable tree).
pub fn snapshot<T: Clone>(dock: &DockState<T>) -> Option<Lay<T>> { read(dock.main_surface(), NodeIndex::root()) }

/// Changes the main surface through its snapshot: `f` gets the snapshot and returns the new one (`None` leaves the dock unchanged); a fresh tree is built from it, so
/// empty leaves cannot survive and no node of the old tree is reused (the corruption of `egui_dock`'s own removal cannot happen). Tabs of floating windows are moved
/// into the main tree. Every GS-15 operation (split, move, merge, close) goes through here.
pub fn edit<T: Clone + PartialEq>(dock: &mut DockState<T>, f: &mut dyn FnMut(Lay<T>) -> Option<Lay<T>>) -> bool {
    let Some(root) = read(dock.main_surface(), NodeIndex::root()) else { return false };
    let before = root.tabs();
    let Some(lay) = f(root) else { return false };
    let others: Vec<T> = dock.iter_all_tabs().filter(|(p, t)| p.surface != SurfaceIndex::main() && !before.contains(t) && lay.tabs().iter().all(|x| x != *t)).map(|(_, t)| t.clone()).collect();
    let mut nd = DockState::new(vec![first_tab(&lay).clone()]);
    build(nd.main_surface_mut(), NodeIndex::root(), &lay);
    for t in others { if nd.find_tab(&t).is_none() { nd.push_to_focused_leaf(t); } }
    *dock = nd;
    true
}

/// Wraps the smallest subtree that holds every leaf with a tab for which `central` is true (the whole tree when there is none) with `wrap` (a new split with the pane
/// next to it): a pane docked at the right or the bottom then sits next to the whole central area, not next to its first leaf.
pub fn wrap_central<T: Clone + PartialEq>(l: Lay<T>, central: &dyn Fn(&T) -> bool, total: usize, wrap: &mut dyn FnMut(Lay<T>) -> Lay<T>) -> Lay<T> {
    match l {
        Lay::Split { horizontal, frac, a, b } if total > 0 => {
            let (ca, cb) = (a.leaves_with(central), b.leaves_with(central));
            if ca == total && cb == 0 { Lay::Split { horizontal, frac, a: Box::new(wrap_central(*a, central, total, wrap)), b } }
            else if cb == total && ca == 0 { Lay::Split { horizontal, frac, a, b: Box::new(wrap_central(*b, central, total, wrap)) } }
            else { wrap(Lay::Split { horizontal, frac, a, b }) }
        }
        other => wrap(other),
    }
}
impl<T: Clone + PartialEq> Docks<T> {
    pub fn slot(&self, s: Side) -> &Slot<T> { match s { Side::Left => &self.left, Side::Right => &self.right, Side::Bottom => &self.bottom } }
    pub fn slot_mut(&mut self, s: Side) -> &mut Slot<T> { match s { Side::Left => &mut self.left, Side::Right => &mut self.right, Side::Bottom => &mut self.bottom } }

    /// The side whose collapsed pane holds `t`, if any.
    pub fn holder(&self, t: &T) -> Option<Side> { Side::ALL.into_iter().find(|s| self.slot(*s).collapsed && self.slot(*s).groups.iter().any(|g| g.tabs.contains(t))) }

    /// The tabs of a collapsed pane in strip order.
    pub fn tabs(&self, s: Side) -> Vec<T> { self.slot(s).groups.iter().flat_map(|g| g.tabs.iter().cloned()).collect() }

    /// Last open size of the pane along its axis (the sum over its groups; the default when it was never measured).
    pub fn size(&self, s: Side) -> f32 {
        // the groups of the left and the right pane are stacked, so the pane is as wide as its widest group
        let g = self.slot(s).groups.iter().map(|g| g.size);
        let v: f32 = if s == Side::Bottom { g.sum() } else { g.fold(0.0, f32::max) };
        if v.is_finite() && v > 20.0 { v } else { s.default_size() }
    }

    /// Takes the tabs of the pane `side` (the tabs for which `member` is true) out of the dock tree. `measure` gives, for a leaf, (position along the axis for ordering,
    /// size along the axis); a leaf that was never drawn reports a non-finite size and gets the default. Returns false when the pane has no open tab.
    pub fn collapse(&mut self, dock: &mut DockState<T>, side: Side, member: &dyn Fn(&T) -> bool, measure: &dyn Fn(&LeafNode<T>) -> (f32, f32)) -> bool {
        if self.slot(side).collapsed { return false; }
        let mut groups: Vec<(f32, Group<T>)> = vec![];
        for (_, leaf) in dock.iter_leaves() {
            let tabs: Vec<T> = leaf.tabs.iter().filter(|t| member(t)).cloned().collect();
            if tabs.is_empty() { continue; }
            let active = leaf.tabs.get(leaf.active.0).and_then(|a| tabs.iter().position(|x| x == a)).unwrap_or(0);
            let (key, size) = measure(leaf);
            let size = if size.is_finite() && size > 20.0 { size } else { side.default_size() };
            groups.push((if key.is_finite() { key } else { 0.0 }, Group { tabs, active, size }));
        }
        if groups.is_empty() { return false; }
        groups.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        remove_tabs(dock, &|t| member(t));
        let slot = self.slot_mut(side);
        slot.collapsed = true;
        slot.groups = groups.into_iter().map(|g| g.1).collect();
        true
    }

    /// Puts the tabs of a collapsed pane back at its edge. `anchor` finds the central tab whose leaf the right and bottom panes are split from; `total` is the width
    /// of the dock area (left pane), `central` the (width, height) of the anchor's leaf (right and bottom panes). Non-finite values fall back to sensible numbers.
    pub fn expand(&mut self, dock: &mut DockState<T>, side: Side, anchor: &dyn Fn(&T) -> bool, total: f32, central: (f32, f32)) -> bool {
        if !self.slot(side).collapsed { return false; }
        let groups = std::mem::take(&mut self.slot_mut(side).groups);
        self.slot_mut(side).collapsed = false;
        let fin = |v: f32, d: f32| if v.is_finite() && v > 50.0 { v } else { d };
        #[allow(unused_variables)]
        let set_active = |tree: &mut egui_dock::Tree<T>, n: NodeIndex, g: &Group<T>| { if let Node::Leaf(l) = &mut tree[n] { l.active = TabIndex(g.active.min(l.tabs.len().saturating_sub(1))); } };
        let tree = dock.main_surface_mut();
        if tree.root_node().is_none() {
            // nothing else is open: the pane becomes the whole dock
            let all: Vec<T> = groups.iter().flat_map(|g| g.tabs.iter().cloned()).collect();
            *dock = DockState::new(all);
            return true;
        }
        match side {
            Side::Left => {
                // one column (2.0.0 phase 9c): the first group (the Flow Navigator) above the others, as wide as the widest group
                let _ = set_active;
                let gs: Vec<&Group<T>> = groups.iter().filter(|g| !g.tabs.is_empty()).collect();
                let w = gs.iter().map(|g| g.size).fold(0.0f32, f32::max);
                let mut col: Option<Lay<T>> = None;
                for g in gs.iter().rev() {
                    let leaf = Lay::Leaf { tabs: g.tabs.clone(), active: g.active.min(g.tabs.len() - 1) };
                    col = Some(match col.take() { None => leaf, Some(below) => Lay::Split { horizontal: false, frac: crate::modes::NAV, a: Box::new(leaf), b: Box::new(below) } });
                }
                let f = (w / fin(total, 1000.0)).clamp(0.06, 0.6);
                if let Some(col) = col { edit(dock, &mut |root| Some(Lay::Split { horizontal: true, frac: f, a: Box::new(col.clone()), b: Box::new(root) })); }
            }
            Side::Right | Side::Bottom => {
                // GS-15: the pane sits next to the whole central area (the smallest subtree holding every leaf with a central tab), so two central panes stay together;
                // `central` is the size of that area (the union of the central leaves)
                let ext = if side == Side::Right { fin(central.0, 800.0) } else { fin(central.1, 500.0) };
                let _ = set_active;
                let gs: Vec<&Group<T>> = groups.iter().filter(|g| !g.tabs.is_empty()).collect();
                // the right pane comes back as one column: its groups stacked top to bottom (Hardware above the Serial Monitor), as wide as the widest group;
                // the bottom pane keeps one strip per group, side by side as before
                let parts: Vec<(f32, Lay<T>)> = if side == Side::Right {
                    let w = gs.iter().map(|g| g.size).fold(0.0f32, f32::max);
                    let mut col: Option<Lay<T>> = None;
                    for (i, g) in gs.iter().enumerate().rev() {
                        let leaf = Lay::Leaf { tabs: g.tabs.clone(), active: g.active.min(g.tabs.len() - 1) };
                        col = Some(match col.take() { None => leaf, Some(below) => Lay::Split { horizontal: false, frac: 1.0 / (gs.len() - i) as f32, a: Box::new(leaf), b: Box::new(below) } });
                    }
                    col.map(|c| vec![(w, c)]).unwrap_or_default()
                } else { gs.iter().map(|g| (g.size, Lay::Leaf { tabs: g.tabs.clone(), active: g.active.min(g.tabs.len() - 1) })).collect() };
                edit(dock, &mut |root| {
                    let total = root.leaves_with(anchor);
                    let mut lay = root;
                    for (size, part) in &parts {
                        // the fraction is the share the old part keeps (right and below)
                        let keep = (1.0 - size / ext).clamp(0.25, 0.94);
                        let mut once = Some(part.clone());
                        lay = wrap_central(lay, anchor, total, &mut |inner| match once.take() {
                            Some(l) => Lay::Split { horizontal: side == Side::Right, frac: keep, a: Box::new(inner), b: Box::new(l) },
                            None => inner,
                        });
                    }
                    Some(lay)
                });
            }
        }
        true
    }
}

// ------------------------------------------------------------------------------------------------------------------ the strips

#[derive(Clone, Copy)]
pub struct StripColors { pub bg: Color32, pub border: Color32, pub text: Color32, pub dim: Color32, pub hover: Color32, pub accent: Color32 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StripAct { None, /// click on title `i`: open (or close) the overlay
    Overlay(usize), /// double-click on a title, or the chevron: dock the pane again
    Expand }

/// A chevron pointing `dir` (0 left, 1 right, 2 up, 3 down) drawn with two lines.
pub fn chevron(p: &egui::Painter, c: egui::Pos2, dir: u8, col: Color32) {
    let s = 4.0;
    let (a, b, m) = match dir { 0 => (pos2(c.x + s * 0.5, c.y - s), pos2(c.x + s * 0.5, c.y + s), pos2(c.x - s * 0.5, c.y)), 1 => (pos2(c.x - s * 0.5, c.y - s), pos2(c.x - s * 0.5, c.y + s), pos2(c.x + s * 0.5, c.y)),
        2 => (pos2(c.x - s, c.y + s * 0.5), pos2(c.x + s, c.y + s * 0.5), pos2(c.x, c.y - s * 0.5)), _ => (pos2(c.x - s, c.y - s * 0.5), pos2(c.x + s, c.y - s * 0.5), pos2(c.x, c.y + s * 0.5)) };
    let st = Stroke::new(1.6, col);
    p.line_segment([a, m], st); p.line_segment([b, m], st);
}

/// Draws the strip of a collapsed pane into `ui` (the whole panel). `titles` are the tab titles; `open` marks the one whose overlay is showing.
/// Left strip: titles read from bottom to top; right strip: top to bottom; bottom strip: left to right. The first control is a chevron that docks the pane again.
pub fn strip(ui: &mut Ui, side: Side, titles: &[String], c: &StripColors, open: Option<usize>) -> StripAct {
    let r = ui.max_rect();
    let painter = ui.painter().clone();
    painter.rect_filled(r, 0.0, c.bg);
    let edge = match side { Side::Left => (pos2(r.right() - 0.5, r.top()), pos2(r.right() - 0.5, r.bottom())), Side::Right => (pos2(r.left() + 0.5, r.top()), pos2(r.left() + 0.5, r.bottom())), Side::Bottom => (pos2(r.left(), r.top() + 0.5), pos2(r.right(), r.top() + 0.5)) };
    painter.line_segment([edge.0, edge.1], Stroke::new(1.0, c.border));
    let mut act = StripAct::None;
    // the chevron button (dock again): points toward the window centre
    let cb = match side { Side::Bottom => Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(STRIP - 4.0, STRIP - 4.0)), _ => Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(STRIP - 4.0, STRIP - 4.0)) };
    let cresp = ui.interact(cb, ui.id().with(("strip-chevron", side.name())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Dock the pane again (double-click a title, or the shortcut)");
    crate::a11y::name(&cresp, "Dock the pane again", true);
    if cresp.hovered() { painter.rect_filled(cb, 4.0, c.hover); }
    chevron(&painter, cb.center(), match side { Side::Left => 1, Side::Right => 0, Side::Bottom => 2 }, c.text);
    if cresp.clicked() { act = StripAct::Expand; }
    let font = FontId::proportional(13.0);
    let mut pos = match side { Side::Bottom => r.left() + STRIP + 4.0, _ => r.top() + STRIP + 6.0 };
    for (i, t) in titles.iter().enumerate() {
        let on = open == Some(i);
        let col = if on { c.text } else { c.dim };
        let galley = painter.layout_no_wrap(t.clone(), font.clone(), col);
        let (w, h) = (galley.size().x, galley.size().y);
        let len = w + 18.0;
        let tab = match side { Side::Bottom => Rect::from_min_size(pos2(pos, r.top() + 2.0), vec2(len, STRIP - 3.0)), _ => Rect::from_min_size(pos2(r.left() + 1.0, pos), vec2(STRIP - 2.0, len)) };
        let resp = ui.interact(tab, ui.id().with(("strip-tab", side.name(), i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("{t}: click to open as an overlay, double-click to dock"));
        crate::a11y::name(&resp, &format!("{t}: pane strip"), true);
        if resp.hovered() || on { painter.rect_filled(tab, 4.0, if on { c.hover } else { c.hover.gamma_multiply(0.7) }); }
        if on { let _ = match side { Side::Left => painter.line_segment([pos2(tab.right() - 1.0, tab.top() + 3.0), pos2(tab.right() - 1.0, tab.bottom() - 3.0)], Stroke::new(2.0, c.accent)),
            Side::Right => painter.line_segment([pos2(tab.left() + 1.0, tab.top() + 3.0), pos2(tab.left() + 1.0, tab.bottom() - 3.0)], Stroke::new(2.0, c.accent)),
            Side::Bottom => painter.line_segment([pos2(tab.left() + 3.0, tab.top() + 1.0), pos2(tab.right() - 3.0, tab.top() + 1.0)], Stroke::new(2.0, c.accent)) }; }
        match side {
            Side::Bottom => { painter.galley(pos2(tab.left() + 9.0, tab.center().y - h * 0.5), galley, col); }
            Side::Left => { painter.add(TextShape::new(pos2(tab.center().x - h * 0.5, tab.bottom() - 9.0), galley, col).with_angle(-std::f32::consts::FRAC_PI_2)); }
            Side::Right => { painter.add(TextShape::new(pos2(tab.center().x + h * 0.5, tab.top() + 9.0), galley, col).with_angle(std::f32::consts::FRAC_PI_2)); }
        }
        if resp.double_clicked() { act = StripAct::Expand; } else if resp.clicked() && act == StripAct::None { act = StripAct::Overlay(i); }
        pos += len + 2.0;
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
    enum T { Welcome, Wave, Flow, Sources, Props, Pins, Out }

    fn layout() -> DockState<T> {
        let mut dock = DockState::new(vec![T::Welcome, T::Wave]);
        let surf = dock.main_surface_mut();
        let [center, _] = surf.split_left(NodeIndex::root(), 0.16, vec![T::Flow]);
        let [center, _] = surf.split_left(center, 0.2, vec![T::Sources]);
        let [center, _] = surf.split_right(center, 0.6, vec![T::Props, T::Pins]);
        surf.split_below(center, 0.58, vec![T::Out]);
        dock
    }
    fn left(t: &T) -> bool { matches!(t, T::Flow | T::Sources) }
    fn right(t: &T) -> bool { matches!(t, T::Props | T::Pins) }
    fn bottom(t: &T) -> bool { matches!(t, T::Out) }
    fn anchor(t: &T) -> bool { matches!(t, T::Welcome | T::Wave) }
    fn count(d: &DockState<T>) -> usize { d.iter_all_tabs().count() }
    // leaves report an index-based key and a fixed size (rects exist only after a frame has been drawn)
    fn measure(l: &LeafNode<T>) -> (f32, f32) { (if l.tabs.contains(&T::Flow) { 0.0 } else { 1.0 }, if l.tabs.contains(&T::Flow) { 180.0 } else { 240.0 }) }

    #[test]
    fn collapse_removes_the_tabs_and_expand_brings_them_back_in_order() {
        let mut d = layout(); let mut k = Docks::default();
        assert_eq!(count(&d), 7);
        assert!(k.collapse(&mut d, Side::Left, &left, &measure));
        assert_eq!(count(&d), 5);
        assert!(d.find_tab(&T::Flow).is_none() && d.find_tab(&T::Sources).is_none());
        assert_eq!(k.tabs(Side::Left), vec![T::Flow, T::Sources]);
        assert_eq!(k.holder(&T::Sources), Some(Side::Left));
        assert!((k.size(Side::Left) - 240.0).abs() < 1e-3, "one column, as wide as its widest group");
        assert!(k.expand(&mut d, Side::Left, &anchor, 1200.0, (800.0, 500.0)));
        assert_eq!(count(&d), 7);
        assert!(d.find_tab(&T::Flow).is_some() && d.find_tab(&T::Sources).is_some());
        assert!(!k.slot(Side::Left).collapsed && k.tabs(Side::Left).is_empty());
    }

    #[test]
    fn right_and_bottom_panes_collapse_independently_and_keep_the_active_tab() {
        let mut d = layout(); let mut k = Docks::default();
        let (n, _) = d.find_tab(&T::Pins).map(|p| (p.node, p.tab)).unwrap();
        let _ = n; let p = d.find_tab(&T::Pins).unwrap(); let _ = d.set_active_tab(p);
        assert!(k.collapse(&mut d, Side::Right, &right, &measure));
        assert!(k.collapse(&mut d, Side::Bottom, &bottom, &measure));
        assert_eq!(count(&d), 4);
        assert!(!k.collapse(&mut d, Side::Right, &right, &measure), "already collapsed");
        assert_eq!(k.slot(Side::Right).groups[0].active, 1, "Pins was the active tab");
        assert!(k.expand(&mut d, Side::Right, &anchor, 1200.0, (900.0, 500.0)));
        assert!(k.slot(Side::Bottom).collapsed && !k.slot(Side::Right).collapsed);
        let p = d.find_tab(&T::Pins).unwrap();
        let leaf = d.iter_leaves().find(|(_, l)| l.tabs.contains(&T::Pins)).unwrap().1;
        assert_eq!(leaf.tabs[leaf.active.0], T::Pins, "active tab restored"); let _ = p;
        assert!(k.expand(&mut d, Side::Bottom, &anchor, 1200.0, (900.0, 500.0)));
        assert_eq!(count(&d), 7);
    }

    #[test]
    fn closed_tabs_are_not_resurrected_and_an_empty_pane_does_not_collapse() {
        let mut d = layout(); let mut k = Docks::default();
        remove_tabs(&mut d, &|t| *t == T::Pins);
        assert!(k.collapse(&mut d, Side::Right, &right, &measure));
        assert_eq!(k.tabs(Side::Right), vec![T::Props]);
        assert!(k.expand(&mut d, Side::Right, &anchor, 1200.0, (900.0, 500.0)));
        assert!(d.find_tab(&T::Pins).is_none());
        let mut d2 = layout(); remove_tabs(&mut d2, &|t| right(t));
        assert!(!k.collapse(&mut d2, Side::Right, &right, &measure), "nothing to collapse");
        assert!(!k.slot(Side::Right).collapsed);
    }

    #[test]
    fn saved_state_round_trips_through_json_and_old_files_still_load() {
        let mut d = layout(); let mut k = Docks::default();
        k.collapse(&mut d, Side::Left, &left, &measure); k.collapse(&mut d, Side::Bottom, &bottom, &measure);
        // egui_dock leaves hold their last drawn rectangles; before the first frame they are infinite, which JSON writes as null (the application saves only after a frame has drawn)
        fn finite(v: &mut serde_json::Value) { match v { serde_json::Value::Array(a) => for x in a { if x.is_null() { *x = serde_json::json!(0.0); } else { finite(x); } }, serde_json::Value::Object(o) => for (k, x) in o { if x.is_null() && (k == "x" || k == "y") { *x = serde_json::json!(0.0); } else { finite(x); } }, _ => {} } }
        let fix = |j: String| -> String { let mut v: serde_json::Value = serde_json::from_str(&j).unwrap(); finite(&mut v); v.to_string() };
        let s = Saved { dock: d.clone(), docks: k.clone(), project: "C:/p".into(), mode: Default::default() };
        let j = fix(serde_json::to_string(&s).unwrap());
        let back: Saved<T> = serde_json::from_str(&j).unwrap();
        assert_eq!(back.docks, k);
        assert_eq!(back.project, "C:/p");
        assert_eq!(back.dock.iter_all_tabs().count(), 4);
        // a file written before collapsing existed holds the bare dock tree
        let bare = fix(serde_json::to_string(&layout()).unwrap());
        assert!(serde_json::from_str::<Saved<T>>(&bare).is_err());
        assert!(serde_json::from_str::<DockState<T>>(&bare).is_ok());
        // a Saved without the docks field takes the default
        let no_docks = format!("{{\"dock\":{}}}", bare);
        let s2: Saved<T> = serde_json::from_str(&no_docks).unwrap();
        assert_eq!(s2.docks, Docks::default());
    }

    #[test]
    fn collapsing_everything_around_the_centre_and_expanding_again_keeps_the_centre() {
        let mut d = layout(); let mut k = Docks::default();
        for (s, f) in [(Side::Left, &left as &dyn Fn(&T) -> bool), (Side::Right, &right), (Side::Bottom, &bottom)] { assert!(k.collapse(&mut d, s, f, &measure)); }
        assert_eq!(count(&d), 2);
        for s in Side::ALL { assert!(k.expand(&mut d, s, &anchor, 1200.0, (900.0, 500.0))); }
        assert_eq!(count(&d), 7);
        assert!(d.find_tab(&T::Welcome).is_some() && d.find_tab(&T::Wave).is_some());
    }

    #[test]
    fn a_right_pane_of_two_stacked_leaves_comes_back_as_one_column() {
        // Props and Pins above Out, all in the right pane (Out stands for the Serial Monitor here)
        let mut d = DockState::new(vec![T::Welcome, T::Wave]);
        let surf = d.main_surface_mut();
        let [_, r] = surf.split_right(NodeIndex::root(), 0.6, vec![T::Props, T::Pins]);
        surf.split_below(r, 0.6, vec![T::Out]);
        let mut k = Docks::default();
        let both = |t: &T| matches!(t, T::Props | T::Pins | T::Out);
        let by_row = |l: &LeafNode<T>| (if l.tabs.contains(&T::Out) { 1.0 } else { 0.0 }, 300.0);
        assert!(k.collapse(&mut d, Side::Right, &both, &by_row));
        assert_eq!(k.slot(Side::Right).groups.len(), 2);
        assert!(k.expand(&mut d, Side::Right, &anchor, 1200.0, (900.0, 500.0)));
        let lay = snapshot(&d).unwrap();
        let Lay::Split { horizontal: true, b, .. } = lay else { panic!("the pane sits right of the centre: {lay:?}") };
        let Lay::Split { horizontal: false, a, b: low, .. } = *b else { panic!("the right pane is one column of two leaves") };
        assert_eq!((a.tabs(), low.tabs()), (vec![T::Props, T::Pins], vec![T::Out]));
    }
}

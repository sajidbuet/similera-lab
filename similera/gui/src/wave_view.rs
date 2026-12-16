// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-9 waveform extras, the part that has no window in it: the order of the rows as a small tree (signals, named dividers, groups, a group may hold one level
// of groups), the colours picked for signals and the buses shown in reverse bit order. Everything here is plain data and logic, unit tested without a window;
// `wave.rs` draws it and edits it through these functions, one undo step per edit.
// Signals are addressed by their index in `Wave::sigs`; dividers and groups by their number in walk order (the order of the tree, top to bottom).
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub enum Node { Sig(usize), Divider(String), Group(Grp) }

#[derive(Clone, Debug, PartialEq)]
pub struct Grp { pub name: String, pub open: bool, pub items: Vec<Node> }

/// What a displayed row is: a signal (by index), a divider or a group header (by number in walk order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item { Sig(usize), Divider(usize), Group(usize) }

/// The view state of a waveform that is not sample data: the row order and grouping, the colour index of signals (by name) and the buses shown in reverse bit order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View { pub layout: Vec<Node>, pub colors: HashMap<String, u8>, pub reversed: HashSet<String>,
                  /// G-11 (W4): buses drawn as an analog trace, by name: the mode bits `ANALOG_SIGNED` and `ANALOG_LINE`
                  pub analog: HashMap<String, u8> }

/// G-11 (W4): analog mode bits: the value is two's complement (else unsigned); neighbouring samples are joined by a sloped line (else steps).
pub const ANALOG_SIGNED: u8 = 1;
pub const ANALOG_LINE: u8 = 2;
/// The `.simwave` text of an analog mode: `unsigned`, `signed`, `unsigned-line`, `signed-line`.
pub fn analog_key(m: u8) -> &'static str { match m & 3 { 0 => "unsigned", 1 => "signed", 2 => "unsigned-line", _ => "signed-line" } }
pub fn analog_from_key(s: &str) -> Option<u8> { match s { "unsigned" => Some(0), "signed" => Some(1), "unsigned-line" => Some(2), "signed-line" => Some(3), _ => None } }

/// How many colours the picker offers (indices into the palette list the drawing code builds from the theme).
pub const N_COLORS: u8 = 8;
/// Longest name of a group or divider.
pub const NAME_MAX: usize = 48;

pub fn clean_name(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect::<String>().trim().to_string() }

impl View {
    /// Every signal of `n` appears exactly once: unknown indices and repeats are dropped, missing signals are appended at the top level.
    pub fn ensure(&mut self, n: usize) {
        fn clean(nodes: &mut Vec<Node>, n: usize, seen: &mut Vec<bool>) {
            nodes.retain(|x| match x { Node::Sig(i) => { if *i < n && !seen[*i] { seen[*i] = true; true } else { false } } _ => true });
            for x in nodes.iter_mut() { if let Node::Group(g) = x { clean(&mut g.items, n, seen); } }
        }
        let mut seen = vec![false; n];
        clean(&mut self.layout, n, &mut seen);
        for (i, s) in seen.iter().enumerate() { if !s { self.layout.push(Node::Sig(i)); } }
    }

    /// The visible rows in order with their depth (0 top level). The members of a closed group are not listed. Signals missing from the tree are listed last.
    pub fn flat(&self, n: usize) -> Vec<(Item, u8)> {
        fn walk(nodes: &[Node], depth: u8, visible: bool, out: &mut Vec<(Item, u8)>, seen: &mut Vec<bool>, gi: &mut usize, di: &mut usize) {
            for x in nodes {
                match x {
                    Node::Sig(i) => { if *i < seen.len() && !seen[*i] { seen[*i] = true; if visible { out.push((Item::Sig(*i), depth)); } } }
                    Node::Divider(_) => { if visible { out.push((Item::Divider(*di), depth)); } *di += 1; }
                    Node::Group(g) => {
                        if visible { out.push((Item::Group(*gi), depth)); }
                        *gi += 1;
                        walk(&g.items, depth + 1, visible && g.open, out, seen, gi, di);
                    }
                }
            }
        }
        let (mut out, mut seen, mut gi, mut di) = (vec![], vec![false; n], 0usize, 0usize);
        walk(&self.layout, 0, true, &mut out, &mut seen, &mut gi, &mut di);
        for (i, s) in seen.iter().enumerate() { if !s { out.push((Item::Sig(i), 0)); } }
        out
    }

    /// Path (indices from the top) of the node of `it`, if there is one. A signal that is only implicit (not in the tree yet) has no path.
    pub fn path_of(&self, it: Item) -> Option<Vec<usize>> {
        fn find(nodes: &[Node], it: Item, path: &mut Vec<usize>, gi: &mut usize, di: &mut usize) -> bool {
            for (k, x) in nodes.iter().enumerate() {
                path.push(k);
                match x {
                    Node::Sig(i) => { if it == Item::Sig(*i) { return true; } }
                    Node::Divider(_) => { if it == Item::Divider(*di) { return true; } *di += 1; }
                    Node::Group(g) => {
                        if it == Item::Group(*gi) { return true; }
                        *gi += 1;
                        if find(&g.items, it, path, gi, di) { return true; }
                    }
                }
                path.pop();
            }
            false
        }
        let (mut p, mut gi, mut di) = (vec![], 0usize, 0usize);
        if find(&self.layout, it, &mut p, &mut gi, &mut di) { Some(p) } else { None }
    }

    fn list_at<'a>(&'a mut self, parent: &[usize]) -> Option<&'a mut Vec<Node>> {
        let mut cur = &mut self.layout;
        for &k in parent { match cur.get_mut(k)? { Node::Group(g) => cur = &mut g.items, _ => return None } }
        Some(cur)
    }
    pub fn node(&self, path: &[usize]) -> Option<&Node> {
        let mut cur = &self.layout;
        for (n, &k) in path.iter().enumerate() {
            let x = cur.get(k)?;
            if n + 1 == path.len() { return Some(x); }
            match x { Node::Group(g) => cur = &g.items, _ => return None }
        }
        None
    }
    pub fn node_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        let (last, parent) = path.split_last()?;
        self.list_at(parent)?.get_mut(*last)
    }
    fn take(&mut self, path: &[usize]) -> Option<Node> {
        let (last, parent) = path.split_last()?;
        let l = self.list_at(parent)?;
        if *last < l.len() { Some(l.remove(*last)) } else { None }
    }
    /// Number of groups in the tree.
    pub fn n_groups(&self) -> usize { fn c(nodes: &[Node]) -> usize { nodes.iter().map(|x| if let Node::Group(g) = x { 1 + c(&g.items) } else { 0 }).sum() } c(&self.layout) }
    pub fn n_dividers(&self) -> usize { fn c(nodes: &[Node]) -> usize { nodes.iter().map(|x| match x { Node::Divider(_) => 1, Node::Group(g) => c(&g.items), _ => 0 }).sum() } c(&self.layout) }

    /// The number of the innermost group that holds signal `i`, if it is in one.
    pub fn group_containing(&self, i: usize) -> Option<usize> {
        let sp = self.path_of(Item::Sig(i))?;
        if sp.len() < 2 { return None; }
        let parent = &sp[..sp.len() - 1];
        (0..self.n_groups()).find(|&k| self.path_of(Item::Group(k)).map_or(false, |p| p == parent))
    }

    /// Name, open state and the number of signals of group `gid`.
    pub fn group_info(&self, gid: usize) -> Option<(String, bool, usize)> {
        match self.path_of(Item::Group(gid)).and_then(|p| self.node(&p)) { Some(Node::Group(g)) => Some((g.name.clone(), g.open, self.group_size(gid))), _ => None }
    }
    pub fn divider_name(&self, did: usize) -> Option<String> { match self.path_of(Item::Divider(did)).and_then(|p| self.node(&p)) { Some(Node::Divider(d)) => Some(d.clone()), _ => None } }

    /// Number of signals below group `gid` (nested groups included).
    pub fn group_size(&self, gid: usize) -> usize {
        fn count(nodes: &[Node]) -> usize { nodes.iter().map(|x| match x { Node::Sig(_) => 1, Node::Group(g) => count(&g.items), _ => 0 }).sum() }
        match self.path_of(Item::Group(gid)).and_then(|p| self.node(&p)) { Some(Node::Group(g)) => count(&g.items), _ => 0 }
    }

    /// Makes a group of the signals `sigs` (those in the tree; a group's members stay in their order of the tree): the group takes the place of the first of them.
    /// Returns false if none of them is in the tree. The new group is open and named `name` (`Group N` if empty).
    pub fn group_signals(&mut self, sigs: &[usize], name: &str) -> bool {
        let mut paths: Vec<(Vec<usize>, usize)> = sigs.iter().filter_map(|&i| self.path_of(Item::Sig(i)).map(|p| (p, i))).collect();
        if paths.is_empty() { return false; }
        paths.sort();
        let first = paths[0].0.clone();
        // remove from the end so that earlier paths stay valid
        let mut taken: Vec<(Vec<usize>, Node)> = vec![];
        for (p, _) in paths.iter().rev() { if let Some(n) = self.take(p) { taken.push((p.clone(), n)); } }
        taken.reverse();
        let items: Vec<Node> = taken.into_iter().map(|t| t.1).collect();
        let nm = { let c = clean_name(name); if c.is_empty() { format!("Group {}", self.n_groups() + 1) } else { c } };
        let g = Node::Group(Grp { name: nm, open: true, items });
        // the group goes where the first signal was; if that list shrank below the index, at its end; a group made inside a depth-1 group cannot hold groups: it only holds signals
        let (last, parent) = first.split_last().unwrap();
        let parent: Vec<usize> = parent.to_vec();
        match self.list_at(&parent) { Some(l) => { let at = (*last).min(l.len()); l.insert(at, g); } None => self.layout.push(g) }
        true
    }

    /// Dissolves group `gid`: its members take its place in its parent. False if there is no such group.
    pub fn ungroup(&mut self, gid: usize) -> bool {
        let Some(path) = self.path_of(Item::Group(gid)) else { return false };
        let Some(Node::Group(g)) = self.take(&path) else { return false };
        let (last, parent) = path.split_last().unwrap();
        let parent = parent.to_vec();
        let l = self.list_at(&parent).unwrap();
        for (k, x) in g.items.into_iter().enumerate() { l.insert(last + k, x); }
        true
    }

    pub fn rename(&mut self, it: Item, name: &str) -> bool {
        let nm = clean_name(name);
        if nm.is_empty() { return false; }
        let Some(p) = self.path_of(it) else { return false };
        match self.node_mut(&p) { Some(Node::Group(g)) => { g.name = nm; true } Some(Node::Divider(d)) => { *d = nm; true } _ => false }
    }
    pub fn toggle_group(&mut self, gid: usize) -> bool {
        let Some(p) = self.path_of(Item::Group(gid)) else { return false };
        match self.node_mut(&p) { Some(Node::Group(g)) => { g.open = !g.open; true } _ => false }
    }
    pub fn set_all_groups(&mut self, open: bool) { fn set(nodes: &mut [Node], open: bool) { for x in nodes { if let Node::Group(g) = x { g.open = open; set(&mut g.items, open); } } } set(&mut self.layout, open); }

    /// A divider named `name` in front of `before` (any row item), in the same list.
    pub fn add_divider_before(&mut self, before: Item, name: &str) -> bool {
        let nm = { let c = clean_name(name); if c.is_empty() { format!("Divider {}", self.n_dividers() + 1) } else { c } };
        let Some(path) = self.path_of(before) else { return false };
        let (last, parent) = path.split_last().unwrap();
        let parent = parent.to_vec();
        match self.list_at(&parent) { Some(l) => { l.insert(*last, Node::Divider(nm)); true } None => false }
    }
    pub fn remove_divider(&mut self, did: usize) -> bool {
        let Some(p) = self.path_of(Item::Divider(did)) else { return false };
        self.take(&p).is_some()
    }

    fn contains_group(n: &Node) -> bool { matches!(n, Node::Group(g) if g.items.iter().any(|x| matches!(x, Node::Group(_)))) }

    /// Moves `src` (a signal, a divider or a whole group) to the place of `dst`: with `into` and a group as `dst`, to the end of that group; otherwise in front
    /// of `dst` in its list; `dst == None` is the end of the top level. A group is never moved into itself, and groups nest one level only (a group that holds a
    /// group is not moved into another group, a group inside a group takes no group). Returns false and changes nothing when the move is not allowed.
    pub fn move_item(&mut self, src: Item, dst: Option<Item>, into: bool) -> bool {
        let Some(sp) = self.path_of(src) else { return false };
        if dst == Some(src) { return false; }
        // target location, computed against the tree as it is now
        let (tpath, tinto) = match dst {
            None => (None, false),
            Some(d) => match self.path_of(d) { Some(p) => (Some(p), into && matches!(d, Item::Group(_))), None => return false },
        };
        // not into itself or its own subtree
        if let Some(tp) = &tpath { if matches!(src, Item::Group(_)) && tp.starts_with(&sp) { return false; } }
        // depth rule: the list that receives the node
        let recv_depth = match (&tpath, tinto) { (None, _) => 0usize, (Some(tp), true) => tp.len(), (Some(tp), false) => tp.len() - 1 };
        let node_is_group = matches!(self.node(&sp), Some(Node::Group(_)));
        if node_is_group && recv_depth >= 1 && (recv_depth >= 2 || self.node(&sp).map_or(false, Self::contains_group)) { return false; }
        let before = self.clone();
        let Some(node) = self.take(&sp) else { return false };
        // removing the node can shift the target path when it is later in the same list
        let adjust = |mut tp: Vec<usize>| -> Vec<usize> {
            let (sl, spar) = sp.split_last().unwrap();
            if tp.len() > spar.len() && tp[..spar.len()] == *spar && tp[spar.len()] > *sl { tp[spar.len()] -= 1; }
            tp
        };
        let ok = match tpath {
            None => { self.layout.push(node); true }
            Some(tp) => {
                let tp = adjust(tp);
                if tinto {
                    match self.node_mut(&tp) { Some(Node::Group(g)) => { g.items.push(node); true } _ => false }
                } else {
                    let (last, parent) = tp.split_last().unwrap();
                    let parent = parent.to_vec();
                    match self.list_at(&parent) { Some(l) => { l.insert((*last).min(l.len()), node); true } None => false }
                }
            }
        };
        if !ok { *self = before; }
        ok
    }

    /// The signal `i` was removed from the signal list: its node goes, larger indices move down by one.
    pub fn forget_signal(&mut self, i: usize) {
        fn fix(nodes: &mut Vec<Node>, i: usize) {
            nodes.retain(|x| !matches!(x, Node::Sig(k) if *k == i));
            for x in nodes.iter_mut() { match x { Node::Sig(k) if *k > i => *k -= 1, Node::Group(g) => fix(&mut g.items, i), _ => {} } }
        }
        fix(&mut self.layout, i);
    }

    // ---- colours and reverse bit order (by signal name)
    pub fn set_color(&mut self, name: &str, idx: Option<u8>) { match idx { Some(i) if i < N_COLORS => { self.colors.insert(name.to_string(), i); } _ => { self.colors.remove(name); } } }
    pub fn color_of(&self, name: &str) -> Option<u8> { self.colors.get(name).copied() }
    pub fn toggle_reversed(&mut self, name: &str) -> bool { if !self.reversed.remove(name) { self.reversed.insert(name.to_string()); true } else { false } }
    pub fn is_reversed(&self, name: &str) -> bool { self.reversed.contains(name) }
    /// G-11 (W4): the analog mode of a bus (None: drawn as value boxes).
    pub fn set_analog(&mut self, name: &str, mode: Option<u8>) { match mode { Some(m) => { self.analog.insert(name.to_string(), m & 3); } None => { self.analog.remove(name); } } }
    pub fn analog_of(&self, name: &str) -> Option<u8> { self.analog.get(name).copied() }

    // ---- the `.simwave` text: `layout` is nested: {"sig":name} | {"divider":name} | {"group":name,"open":bool,"items":[...]}
    pub fn layout_json(&self, names: &[String]) -> Value {
        fn conv(nodes: &[Node], names: &[String]) -> Value {
            Value::Array(nodes.iter().filter_map(|x| match x {
                Node::Sig(i) => names.get(*i).map(|n| json!({ "sig": n })),
                Node::Divider(d) => Some(json!({ "divider": d })),
                Node::Group(g) => Some(json!({ "group": g.name, "open": g.open, "items": conv(&g.items, names) })),
            }).collect())
        }
        conv(&self.layout, names)
    }

    /// Reads a `layout` array: signals that are not in `names` are skipped, deeper nesting than one level is flattened into the group it sits in, unknown keys are ignored.
    pub fn layout_from_json(v: &Value, names: &[String]) -> Vec<Node> {
        fn conv(v: &Value, names: &[String], depth: u8) -> Vec<Node> {
            let mut out = vec![];
            let Some(a) = v.as_array() else { return out };
            for e in a {
                if let Some(n) = e["sig"].as_str() { if let Some(i) = names.iter().position(|x| x == n) { out.push(Node::Sig(i)); } }
                else if let Some(d) = e["divider"].as_str() { let c = clean_name(d); out.push(Node::Divider(if c.is_empty() { "Divider".into() } else { c })); }
                else if let Some(g) = e["group"].as_str() {
                    let items = conv(&e["items"], names, depth + 1);
                    if depth >= 2 {
                        // a group inside a depth-1 group: its members are kept, in the group they were found in
                        out.extend(items.into_iter().filter(|x| !matches!(x, Node::Group(_))));
                    } else {
                        let c = clean_name(g);
                        out.push(Node::Group(Grp { name: if c.is_empty() { "Group".into() } else { c }, open: e["open"].as_bool().unwrap_or(true), items }));
                    }
                }
            }
            out
        }
        conv(v, names, 0)
    }

    /// The keys a loaded `.simwave` has that this program does not know (kept and written back, so a file of a newer version loses nothing).
    pub fn known_top_keys() -> &'static [&'static str] { &["format", "signals", "layout", "px_per_ns", "cursor_a", "cursor_b", "snap", "grid", "note", "markers", "derived"] }
    pub fn known_signal_keys() -> &'static [&'static str] { &["name", "radix", "expanded", "color", "reversed", "analog"] }
    pub fn extra_of(v: &Value, known: &[&str]) -> Map<String, Value> { v.as_object().map(|o| o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: usize) -> Vec<String> { (0..n).map(|i| format!("s{i}")).collect() }
    fn flat_ids(v: &View, n: usize) -> Vec<String> { v.flat(n).into_iter().map(|(i, d)| format!("{}{}", match i { Item::Sig(k) => format!("s{k}"), Item::Divider(k) => format!("D{k}"), Item::Group(k) => format!("G{k}") }, if d > 0 { format!("/{d}") } else { String::new() })).collect() }
    fn view(n: usize) -> View { let mut v = View::default(); v.ensure(n); v }

    #[test]
    fn a_flat_tree_lists_the_signals_in_order() {
        let v = view(4);
        assert_eq!(flat_ids(&v, 4), ["s0", "s1", "s2", "s3"]);
        // signals missing from the tree are listed last, repeats and unknown indices are dropped by ensure
        let mut w = View { layout: vec![Node::Sig(2), Node::Sig(2), Node::Sig(9)], ..Default::default() };
        assert_eq!(flat_ids(&w, 4), ["s2", "s0", "s1", "s3"]);
        w.ensure(4);
        assert_eq!(w.layout, vec![Node::Sig(2), Node::Sig(0), Node::Sig(1), Node::Sig(3)]);
    }

    #[test]
    fn grouping_takes_the_first_place_and_a_closed_group_hides_its_members() {
        let mut v = view(5);
        assert!(v.group_signals(&[3, 1], "bus A"));
        assert_eq!(flat_ids(&v, 5), ["s0", "G0", "s1/1", "s3/1", "s2", "s4"]);
        assert_eq!(v.group_size(0), 2);
        assert!(v.toggle_group(0));
        assert_eq!(flat_ids(&v, 5), ["s0", "G0", "s2", "s4"], "closed: the members are not rows");
        // every signal is still in the tree exactly once
        let mut w = v.clone(); w.ensure(5);
        assert_eq!(w.layout, v.layout);
        assert!(!v.group_signals(&[], "x"));
    }

    #[test]
    fn ungroup_puts_the_members_back_in_the_place_of_the_group() {
        let mut v = view(4);
        v.group_signals(&[1, 2], "g");
        assert!(v.ungroup(0));
        assert_eq!(flat_ids(&v, 4), ["s0", "s1", "s2", "s3"]);
        assert!(!v.ungroup(0));
    }

    #[test]
    fn groups_nest_one_level() {
        let mut v = view(6);
        v.group_signals(&[0, 1, 2], "outer");
        v.group_signals(&[3, 4], "other");
        // move the second group into the first: allowed (depth 1)
        assert!(v.move_item(Item::Group(1), Some(Item::Group(0)), true));
        assert_eq!(flat_ids(&v, 6), ["G0", "s0/1", "s1/1", "s2/1", "G1/1", "s3/2", "s4/2", "s5"]);
        // a group with a group inside cannot go into another group, and nothing nests deeper
        v.group_signals(&[5], "third");
        assert!(!v.move_item(Item::Group(0), Some(Item::Group(2)), true), "outer holds a group");
        assert!(!v.move_item(Item::Group(2), Some(Item::Group(1)), true), "a depth-1 group takes no group");
        assert!(!v.move_item(Item::Group(0), Some(Item::Group(1)), true), "not into its own subtree");
        assert_eq!(v.n_groups(), 3);
    }

    #[test]
    fn dividers_are_added_renamed_and_removed() {
        let mut v = view(3);
        assert!(v.add_divider_before(Item::Sig(1), "inputs above"));
        assert_eq!(flat_ids(&v, 3), ["s0", "D0", "s1", "s2"]);
        assert!(v.rename(Item::Divider(0), "  outputs  "));
        assert_eq!(v.layout[1], Node::Divider("outputs".into()));
        assert!(!v.rename(Item::Divider(0), "   "), "an empty name is refused");
        assert!(v.remove_divider(0) && !v.remove_divider(0));
        assert_eq!(flat_ids(&v, 3), ["s0", "s1", "s2"]);
        // names are cut to the limit and lose control characters
        assert_eq!(clean_name(&format!("a\u{7}{}", "x".repeat(80))).chars().count(), NAME_MAX);
    }

    #[test]
    fn moving_a_row_in_front_of_another_or_into_a_group() {
        let mut v = view(4);
        assert!(v.move_item(Item::Sig(3), Some(Item::Sig(1)), false));
        assert_eq!(flat_ids(&v, 4), ["s0", "s3", "s1", "s2"]);
        assert!(v.move_item(Item::Sig(0), None, false), "to the end");
        assert_eq!(flat_ids(&v, 4), ["s3", "s1", "s2", "s0"]);
        v.group_signals(&[1], "g");
        assert!(v.move_item(Item::Sig(2), Some(Item::Group(0)), true), "into the group, at its end");
        assert_eq!(flat_ids(&v, 4), ["s3", "G0", "s1/1", "s2/1", "s0"]);
        // out of the group again, in front of s0
        assert!(v.move_item(Item::Sig(1), Some(Item::Sig(0)), false));
        assert_eq!(flat_ids(&v, 4), ["s3", "G0", "s2/1", "s1", "s0"]);
        // moving a row onto itself, or onto something that is not there, changes nothing
        let before = v.clone();
        assert!(!v.move_item(Item::Sig(2), Some(Item::Sig(2)), false));
        assert!(!v.move_item(Item::Sig(2), Some(Item::Sig(9)), false));
        assert_eq!(v, before);
        // a later target in the same list shifts by one when the moved node was in front of it
        let mut w = view(4);
        assert!(w.move_item(Item::Sig(0), Some(Item::Sig(2)), false));
        assert_eq!(flat_ids(&w, 4), ["s1", "s0", "s2", "s3"]);
    }

    #[test]
    fn removing_a_signal_renumbers_the_tree() {
        let mut v = view(4);
        v.group_signals(&[2, 3], "g");
        v.forget_signal(1);
        assert_eq!(flat_ids(&v, 3), ["s0", "G0", "s1/1", "s2/1"]);
        v.forget_signal(2);
        assert_eq!(flat_ids(&v, 2), ["s0", "G0", "s1/1"]);
    }

    #[test]
    fn colours_and_reverse_order_are_by_name() {
        let mut v = view(2);
        v.set_color("s0", Some(3));
        assert_eq!(v.color_of("s0"), Some(3));
        v.set_color("s0", Some(200));
        assert_eq!(v.color_of("s0"), None, "an index outside the picker clears the colour");
        assert!(v.toggle_reversed("s1") && v.is_reversed("s1"));
        assert!(!v.toggle_reversed("s1") && !v.is_reversed("s1"));
    }

    #[test]
    fn the_layout_text_round_trips_and_is_cleaned_on_load() {
        let n = names(5);
        let mut v = view(5);
        v.group_signals(&[1, 2], "pair");
        v.add_divider_before(Item::Sig(4), "outputs");
        v.group_signals(&[3], "solo");
        v.move_item(Item::Group(1), Some(Item::Group(0)), true);
        let j = v.layout_json(&n);
        let back = View::layout_from_json(&j, &n);
        assert_eq!(back, v.layout, "{j}");
        // unknown signal names are skipped, a group in a depth-1 group is flattened, unknown keys are ignored
        let text = serde_json::json!([{ "sig": "s0", "future": 1 }, { "sig": "nope" }, { "group": "a", "open": false, "items": [{ "group": "b", "items": [{ "group": "c", "items": [{ "sig": "s1" }] }, { "sig": "s2" }] }] }, { "divider": "" }]);
        let l = View::layout_from_json(&text, &n);
        assert_eq!(l[0], Node::Sig(0));
        match &l[1] { Node::Group(g) => { assert_eq!(g.name, "a"); assert!(!g.open); assert!(matches!(&g.items[0], Node::Group(b) if b.items == vec![Node::Sig(1), Node::Sig(2)])); } x => panic!("{x:?}") }
        assert_eq!(l[2], Node::Divider("Divider".into()));
        let mut w = View { layout: l, ..Default::default() };
        w.ensure(5);
        assert_eq!(flat_ids(&w, 5), ["s0", "G0", "D0", "s3", "s4"], "the group a is closed, so its members and the group inside it are not rows; s3 and s4 were missing from the file and come last");
        w.set_all_groups(true);
        assert_eq!(flat_ids(&w, 5), ["s0", "G0", "G1/1", "s1/2", "s2/2", "D0", "s3", "s4"], "open: a group of a group");
    }

    #[test]
    fn unknown_keys_are_found_for_the_write_back() {
        let v = serde_json::json!({ "format": 1, "signals": [], "from_the_future": { "a": 1 }, "grid": "x" });
        let e = View::extra_of(&v, View::known_top_keys());
        assert_eq!(e.len(), 1);
        assert!(e.contains_key("from_the_future"));
    }
}

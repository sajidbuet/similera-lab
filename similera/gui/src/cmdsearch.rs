// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Command search (Ctrl+Shift+P, review W7): the state of its window and the order of the matches. The commands themselves come from the ribbon's
// tables and a short list in `main.rs`, so that a command has one name everywhere.

#[derive(Default)]
pub struct State { pub open: bool, pub focus: bool, pub text: String, pub sel: usize }

/// One command as the search sees it: its name, where it is found, and its explanation.
pub struct Entry { pub name: String, pub place: String, pub tip: String }

/// How well `e` fits the typed words (smaller is better); None: a word is in none of its texts.
fn score(e: &Entry, query: &str) -> Option<u8> {
    let (n, p, t) = (e.name.to_lowercase(), e.place.to_lowercase(), e.tip.to_lowercase());
    let q = query.trim().to_lowercase();
    if q.is_empty() { return Some(0); }
    if n == q { return Some(0); }
    let mut worst = 1;
    for w in q.split_whitespace() {
        let s = if n.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(w)) { 1 } else if n.contains(w) { 2 } else if p.contains(w) { 3 } else if t.contains(w) { 4 } else { return None };
        worst = worst.max(s);
    }
    Some(worst)
}

/// The indices of the entries that fit, the best first; equal ones keep their order.
pub fn find(all: &[Entry], query: &str) -> Vec<usize> {
    let mut v: Vec<(u8, usize)> = all.iter().enumerate().filter_map(|(i, e)| score(e, query).map(|s| (s, i))).collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_before_places_and_explanations() {
        let e = |n: &str, p: &str, t: &str| Entry { name: n.into(), place: p.into(), tip: t.into() };
        let all = [e("Memory", "Simulation", "the words of a memory"), e("Run Simulation", "Home", "the testbench"), e("Simulation Results", "Simulation", "waves"), e("Go to Line", "Edit", "jump")];
        assert_eq!(find(&all, "sim"), vec![1, 2, 0]);
        assert_eq!(find(&all, "run sim"), vec![1]);
        assert_eq!(find(&all, "testbench"), vec![1]);
        assert_eq!(find(&all, "").len(), 4);
        assert!(find(&all, "zebra").is_empty());
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// From the wires to the pin file: which port of the design belongs on which pin of the board. The pin file stays the only place that says so; this
// proposes ports for the wired pins that have none, and writes a choice into the file, line by line, leaving the other lines as they are.
use super::*;
use crate::board::PortBit;

/// A board pin that is wired on the breadboard.
#[derive(Clone, Debug, PartialEq)]
pub struct PinRow {
    pub key: String,
    pub res: String,
    /// what the breadboard has on it: `LED1 (led[0])`, `S1`; empty: nothing yet
    pub to: String,
    /// the design drives this pin (an LED, a display, a chip's input hangs on it); `None`: cannot be told
    pub out: Option<bool>,
    /// the port the pin file gives it
    pub port: Option<String>,
    /// the port proposed for it
    pub propose: Option<String>,
}

fn plain(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase() }

/// The wired pins with what is on them. A proposal takes the port whose name is the part's label, else the next free port of the right direction.
pub fn rows(d: &Doc, c: &Circuit, b: &BoardPins, ports: &[PortBit], assigned: &BTreeMap<String, String>) -> Vec<PinRow> {
    let mut v: Vec<PinRow> = vec![];
    for q in &b.pins {
        let (Some(res), Some(net)) = (q.res.clone(), c.net_at(&Place::Board(q.key.clone()))) else { continue };
        if q.reserved.is_some() || c.legs_on(net).is_empty() && !d.wires.iter().any(|w| [&w.from, &w.to].iter().any(|x| **x == format!("board.{}", q.key))) { continue; }
        // the parts on the pin's own net and behind one resistor or switch
        let mut near = vec![net];
        for (a, x, l) in &c.links { if !matches!(l, Link::Weak) { if *a == net { near.push(*x); } else if *x == net { near.push(*a); } } }
        let near: Vec<usize> = near.into_iter().filter(|n| *n == net || c.supply[*n].is_none()).collect();
        let (mut names, mut out) = (vec![], None);
        for n in &near { for (k, leg) in c.legs_on(*n) {
            let p = &d.parts[*k];
            let (what, dir) = match p.kind.as_str() {
                "resistor" => continue,
                "led" | "digit1" | "digit4" => (true, Some(true)),
                "button" | "slide" | "dip4" | "dip8" => (true, Some(false)),
                "tm1638" => (true, Some(true)),
                kind => (true, chips::logic(kind).zip(leg.parse::<usize>().ok()).map(|(g, i)| !g.drives(i - 1))),
            };
            if what && !names.contains(k) { names.push(*k); }
            if out.is_none() { out = dir; }
        } }
        let to = names.iter().map(|k| { let p = &d.parts[*k]; if p.label.is_empty() { p.id.clone() } else { format!("{} ({})", p.id, p.label) } }).collect::<Vec<_>>().join(", ");
        v.push(PinRow { key: q.key.clone(), res: res.clone(), to, out, port: assigned.iter().find(|x| *x.1 == res).map(|x| x.0.clone()), propose: None });
        // by name: the label of a part, or of one switch
        if v.last().map_or(false, |r| r.port.is_none()) {
            let mut labels: Vec<String> = names.iter().map(|k| plain(&d.parts[*k].label)).collect();
            for t in &c.controls { if near.contains(&t.net.unwrap_or(usize::MAX)) { labels.push(plain(&control_name(d, t))); } }
            let hit = ports.iter().find(|x| !assigned.contains_key(&x.name) && !plain(&x.name).is_empty() && labels.contains(&plain(&x.name))).map(|x| x.name.clone());
            if hit.is_some() && !v.iter().any(|r| r.propose == hit) { v.last_mut().unwrap().propose = hit; }
        }
    }
    for i in 0..v.len() {
        if v[i].port.is_some() || v[i].propose.is_some() { continue; }
        let Some(out) = v[i].out else { continue };
        let free = ports.iter().find(|x| x.inout || x.input != out).is_some().then(|| ports.iter().find(|x| (x.inout || x.input != out) && !assigned.contains_key(&x.name) && !crate::board::CLOCK_ALIASES.contains(&x.base.to_lowercase().as_str()) && !v.iter().any(|r| r.propose.as_ref() == Some(&x.name)))).flatten();
        v[i].propose = free.map(|x| x.name.clone());
    }
    v
}

/// The project's pin file, or the one it will get: (name, text).
pub fn file_of(p: &Project) -> (String, String) { pin_text(p).map(|(n, t)| (n.to_string(), t.to_string())).unwrap_or_else(|| (format!("{}.{}", p.top, crate::pack::pin_file(&p.part, p.get("pack"))), String::new())) }
/// The pin file with port `bit` on resource `r` (`None`: on no pin). A `pull` keeps an open input high.
pub fn set_pin(file: &str, text: &str, bit: &str, r: Option<&crate::board::Resource>, pull: bool) -> String {
    if !crate::board::is_cst(file) { return crate::board::set_xdc_pin(text, bit, r, pull); }
    let mut o: String = text.split_inclusive('\n').filter(|l| crate::cst::port_of_line(l).as_deref() != Some(bit)).collect();
    if let Some(r) = r {
        if !o.is_empty() && !o.ends_with('\n') { o.push('\n'); }
        let mut r = r.clone();
        if pull { r.pull = "UP".into(); }
        o += &crate::cst::port_lines(bit, &r);
    }
    o
}
/// Does port `bit` on a pin need the pin's own pull-up: an input that only a switch to ground reaches?
pub fn wants_pull(c: &Circuit, net: usize) -> bool {
    let near: Vec<_> = c.links.iter().filter(|x| x.0 == net || x.1 == net).collect();
    !near.is_empty() && near.iter().all(|x| matches!(x.2, Link::Switch { .. })) && near.iter().all(|x| c.supply[if x.0 == net { x.1 } else { x.0 }] == Some(0.0))
}

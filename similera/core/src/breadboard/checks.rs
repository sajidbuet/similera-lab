// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// What to correct before the wiring is built on the desk (breadboard-plan.md, section 4). Rules on the wiring, no electrical calculation.
use super::*;

/// The findings: (id, key, how severe at most, in short). Their explanations are in `explanations.md`.
pub const BB_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("BB-001", "end-not-there", Sev::Error, "a wire or part points to a place that is not there"),
    ("BB-002", "short-circuit", Sev::Error, "plus and ground are joined"),
    ("BB-003", "hole-taken", Sev::Error, "two things in one hole"),
    ("BB-004", "too-much-voltage", Sev::Error, "too much voltage at an fpga pin"),
    ("BB-005", "outputs-joined", Sev::Error, "two outputs work against each other"),
    ("BB-006", "led-no-resistor", Sev::Warning, "an led without a resistor"),
    ("BB-007", "led-reversed", Sev::Warning, "an led the wrong way round"),
    ("BB-008", "input-open", Sev::Warning, "an input without a level"),
    ("BB-009", "no-pull-resistor", Sev::Warning, "a button or switch leaves the wire open"),
    ("BB-010", "chip-no-supply", Sev::Error, "a chip without supply or ground"),
    ("BB-011", "wrong-supply", Sev::Error, "the supply does not suit the chip family"),
    ("BB-012", "pin-not-for-design", Sev::Error, "this pin of the board cannot be used"),
    ("BB-013", "low-bank-voltage", Sev::Warning, "the pin's voltage is too low for an led"),
    ("BB-014", "pin-shared", Sev::Info, "the pin is also used on the board"),
    ("BB-015", "pin-no-port", Sev::Warning, "the wired pin has no port of the design"),
    ("BB-016", "leg-loose", Sev::Warning, "a leg is not connected"),
    ("BB-017", "wire-colour", Sev::Info, "an unusual colour for a supply wire"),
    ("BB-018", "parts-overlap", Sev::Error, "two parts lie on each other"),
    ("BB-019", "levels-differ", Sev::Warning, "74ls, 74hc or 3.3 v levels that do not suit each other"),
];

/// All findings, the errors first.
pub fn check(d: &Doc, c: &Circuit, b: Option<&BoardPins>) -> Vec<Note> {
    let mut o = c.errors.clone();
    let id = |k: usize| d.parts[k].id.clone();
    let mut add = |i: &'static str, s: Sev, t: String, at: Vec<String>| { let n = note(i, s, t, at); if !o.contains(&n) { o.push(n); } };
    let (err, warn, info) = (Sev::Error, Sev::Warning, Sev::Info);
    let mut seen = BTreeSet::new();
    for p in &d.parts { if !seen.insert(&p.id) { add("BB-001", err, format!("two parts are called {}", p.id), vec![p.id.clone()]); } }
    for (p, who) in &c.used { if who.len() > 1 && matches!(p, Place::Hole(..) | Place::Rail(..)) { add("BB-003", err, format!("{} holds {}: a hole takes one", p.words(), who.join(" and ")), vec![p.text()]); } }

    // ---- what drives each net
    let n = c.nets.len();
    let volts_of = |s: Option<f32>| s.filter(|v| *v > 0.0);
    let mut out_of: Vec<Vec<(String, bool, Option<f32>)>> = vec![vec![]; n]; // (who, only pulls low, volts of a high level)
    let mut reads: Vec<Vec<String>> = vec![vec![]; n];
    let wired = |net: usize| c.legs[net].len() + c.nets[net].iter().filter(|p| matches!(p, Place::Board(_))).count() > 1 || d.wires.iter().any(|w| Place::parse(&w.from).ok().and_then(|p| c.net_at(&p)) == Some(net));
    let mut idle: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for q in &c.chips {
        let (p, g) = (&d.parts[q.part], chips::logic(&d.parts[q.part].kind).expect("a chip of the circuit is in the table"));
        let (vcc, gnd) = (q.nets[g.vcc], q.nets[g.gnd]);
        for (net, pin, want) in [(vcc, g.vcc, "+"), (gnd, g.gnd, "-")] {
            let v = c.supply[net];
            if want == "-" && v != Some(0.0) || want == "+" && volts_of(v).is_none() { add("BB-010", err, format!("{} has no {}: join pin {} to the {want} rail", p.id, if want == "+" { "supply" } else { "ground" }, pin + 1), vec![p.id.clone()]); }
        }
        if let Some(v) = volts_of(c.supply[vcc]) {
            if p.family() == "74LS" && v < LS_MIN_V { add("BB-011", err, format!("{}: a 74LS chip does not work on {v} V{}: it needs 5 V (4.75 to 5.25 V). Right-click it and take 74HC, which works on 3.3 V", p.id, if b.map_or(false, |b| b.beside) { " from a Pmod connector" } else { "" }), vec![p.id.clone()]); }
            if p.family() == "74HC" && v < 2.0 { add("BB-011", warn, format!("{}: a 74HC chip needs 2 to 6 V, it gets {v} V", p.id), vec![p.id.clone()]); }
        }
        for (i, net) in q.nets.iter().enumerate() {
            if g.drives(i) { out_of[*net].push((format!("{} pin {}", p.id, i + 1), g.outs.iter().any(|x| x.0 == i && x.2), c.supply[vcc])); }
            // an input of a gate that is not used: a hint for the whole chip, below
            if g.ins.contains(&i) && !wired(*net) { let f = g.feeds(i); if !f.is_empty() && f.iter().all(|k| !wired(q.nets[*k])) { idle.entry(p.id.clone()).or_default().push(i + 1); continue; } }
            if g.ins.contains(&i) && !g.high.contains(&i) { reads[*net].push(format!("{} pin {} ({})", p.id, i + 1, g.pins[i].trim_start_matches('/'))); }
        }
    }
    let boards = b.map(|b| b.pins.as_slice()).unwrap_or_default();
    for t in &c.taps {
        let q = &boards[t.pin];
        let who = format!("board pin {} (`{}`)", q.name, t.port.bit);
        if t.port.input || t.port.inout { if !t.port.pull_up { reads[t.net].push(who.clone()); } }
        if !t.port.input && !t.port.inout { out_of[t.net].push((who, false, q.io)); }
    }
    // ---- levels: 74LS and 74HC together, a 3.3 V pin on a 5 V chip
    let fam = |ls: bool| -> Vec<&Chip> { c.chips.iter().filter(|q| (d.parts[q.part].family() == "74LS") == ls).collect() };
    let (ls, hc) = (fam(true), fam(false));
    // (chip, pin, net) of the signal pins that drive, or that read
    let legs = |v: &[&Chip], out: bool| -> Vec<(usize, usize, usize)> { v.iter().flat_map(|q| { let g = chips::logic(&d.parts[q.part].kind).expect("a chip of the circuit is in the table"); q.nets.iter().enumerate().filter(move |(i, _)| if out { g.drives(*i) } else { g.ins.contains(i) }).map(|(i, n)| (q.part, i + 1, *n)).collect::<Vec<_>>() }).collect() };
    let high = |k: usize| c.chips.iter().find(|q| q.part == k).and_then(|q| chips::logic(&d.parts[k].kind).and_then(|g| c.supply[q.nets[g.vcc]])).unwrap_or(0.0);
    if !ls.is_empty() && !hc.is_empty() {
        let names = |v: &[&Chip]| v.iter().map(|q| id(q.part)).collect::<Vec<_>>().join(", ");
        let at: Vec<String> = ls.iter().chain(&hc).map(|q| id(q.part)).collect();
        add("BB-019", warn, format!("74LS ({}) and 74HC ({}) chips are mixed, and their voltage levels differ: use one family (right-click a chip)", names(&ls), names(&hc)), at);
        let (drive, read) = (legs(&ls, true), legs(&hc, false));
        for (a, i, n) in &drive { for (x, j, m) in &read { if n == m && high(*x) >= 4.5 { add("BB-019", warn, format!("{} pin {i} (74LS) drives {} pin {j} (74HC): its 1 may be only 2.5 V, and a 74HC chip on 5 V needs more than 3.15 V", id(*a), id(*x)), vec![id(*a), id(*x)]); } } }
    }
    for (i, q) in boards.iter().enumerate() {
        let Some(net) = c.net_at(&Place::Board(q.key.clone())).filter(|_| q.volts.is_none()) else { continue };
        if b.map_or(false, |b| b.beside) { for (k, ..) in legs(&ls, true).iter().chain(&legs(&ls, false)).filter(|x| x.2 == net) {
            add("BB-019", warn, format!("Pmod pin {} is wired to {}, a 74LS chip: the Pmod works with 3.3 V, a 74LS chip with 5 V. Use a 74HC chip on 3.3 V", q.name, id(*k)), vec![format!("board.{}", q.key), id(*k)]);
        } }
        if c.taps.iter().any(|t| t.pin == i && !t.port.input) { for (k, j, _) in legs(&hc, false).iter().filter(|x| x.2 == net && high(x.0) >= 4.5) {
            add("BB-019", warn, format!("board pin {} gives {} V to {} pin {j}: a 74HC chip on 5 V needs more than that for a sure 1. Supply the chip with 3.3 V", q.name, q.io.unwrap_or(3.3), id(*k)), vec![format!("board.{}", q.key), id(*k)]);
        } }
    }
    for (_, l) in &c.modules { out_of[l[4]].push(("the module's DIO".into(), true, None)); }

    // ---- resistors: a net's supply behind one, and whether an LED has one in its path
    let sup = |net: usize| c.supply[net].map(|v| if v > 0.0 { format!("+{v} V") } else { "GND".to_string() });
    for net in 0..n {
        // outputs against each other and against the supply
        let hard: Vec<&(String, bool, Option<f32>)> = out_of[net].iter().filter(|x| !x.1).collect();
        if hard.len() > 1 { add("BB-005", err, format!("two outputs are joined: {}", hard.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" and ")), c.nets[net].iter().map(Place::text).collect()); }
        if let (Some(s), Some(x)) = (sup(net), out_of[net].first()) { add("BB-005", err, format!("{} is an output and is joined to {s}", x.0), c.nets[net].iter().map(Place::text).collect()); }
    }
    for (a, bb, l) in &c.links {
        if let Link::Switch { ctl, .. } = l {
            let q = id(c.controls[*ctl].part);
            if let (Some(x), Some(y)) = (c.supply[*a], c.supply[*bb]) { if (x > 0.0) != (y > 0.0) { add("BB-002", err, format!("{q} joins the supply to ground when it is closed"), vec![q.clone()]); } }
            for (x, y) in [(*a, *bb), (*bb, *a)] {
                if let (Some(s), Some(w)) = (sup(x), out_of[y].iter().find(|w| !w.1)) { add("BB-005", warn, format!("{q} joins the output {} to {s} when it is closed", w.0), vec![q.clone()]); }
            }
        }
    }

    for (u, v) in idle { add("BB-008", info, format!("{u}: pins {} belong to gates that are not used; on the desk join these inputs to ground or +", v.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(", ")), vec![u.clone()]); }
    // ---- open inputs: nothing that ever drives, or only a switch without a pull-up
    for net in 0..n {
        if reads[net].is_empty() || c.supply[net].is_some() || !out_of[net].is_empty() || c.pulls.contains(&net) { continue; }
        let near: Vec<&(usize, usize, Link)> = c.links.iter().filter(|x| x.0 == net || x.1 == net).collect();
        let who = reads[net].join(", ");
        if near.is_empty() { add("BB-008", warn, format!("{who}: an input is left open; it needs a level, or a wire to + or ground"), c.nets[net].iter().map(Place::text).collect()); continue; }
        if near.iter().any(|x| !matches!(x.2, Link::Switch { .. })) { continue; }
        // only switches: some position leaves the net open?
        let mut ctls: Vec<usize> = near.iter().filter_map(|x| if let Link::Switch { ctl, .. } = x.2 { Some(ctl) } else { None }).collect();
        ctls.sort(); ctls.dedup();
        let both = |k: usize| [true, false].iter().all(|w| near.iter().any(|x| x.2 == Link::Switch { ctl: k, on: *w }));
        if !ctls.iter().any(|k| both(*k)) {
            let s = near.iter().find_map(|x| sup(if x.0 == net { x.1 } else { x.0 })).unwrap_or_default();
            let (r, to) = if s == "GND" { ("pull-up", "+") } else { ("pull-down", "ground") };
            add("BB-009", warn, format!("{} leaves {who} open when it is not closed: add a {r} resistor (10 kOhm to {to}){}", id(c.controls[ctls[0]].part), if r == "pull-up" && who.starts_with("board pin") { ", or turn on the pin's own pull-up" } else { "" }), vec![id(c.controls[ctls[0]].part)]);
        }
    }

    // ---- lamps
    let mut bare: BTreeSet<usize> = BTreeSet::new();
    let direct = |net: usize| c.supply[net].is_some() || !out_of[net].is_empty() || c.links.iter().any(|x| (x.0 == net || x.1 == net) && matches!(x.2, Link::Switch { .. }));
    let behind = |net: usize| c.supply[net].or_else(|| if !out_of[net].is_empty() { None } else { let v: Vec<f32> = c.links.iter().filter(|x| x.2 != Link::Weak && !matches!(x.2, Link::Switch { .. })).filter_map(|x| if x.0 == net { c.supply[x.1] } else if x.1 == net { c.supply[x.0] } else { None }).collect(); if v.len() == 1 { Some(v[0]) } else { None } });
    for l in &c.lamps {
        let p = &d.parts[l.part];
        if direct(l.anode) && direct(l.cathode) && bare.insert(l.part) {
            add("BB-006", warn, format!("{} has no resistor: put about 330 Ohm in series, or the LED and the output are overloaded", p.id), vec![p.id.clone()]);
        }
        if p.kind == "led" && (behind(l.anode) == Some(0.0) || volts_of(behind(l.cathode)).is_some()) {
            add("BB-007", warn, format!("{} is the wrong way round: the long leg goes to +", p.id), vec![p.id.clone()]);
        }
    }

    // ---- voltages at the board's pins, and pins with another job
    for (i, q) in boards.iter().enumerate() {
        let Some(net) = c.net_at(&Place::Board(q.key.clone())) else { continue };
        if q.volts.is_some() || !wired(net) { continue; }
        let at = vec![format!("board.{}", q.key)];
        if let Some(why) = &q.reserved { add("BB-012", err, format!("board pin {} is taken: {why}", q.name), at.clone()); continue; }
        let Some(io) = q.io else { add("BB-012", err, format!("board pin {} cannot be used by a design", q.name), at.clone()); continue };
        // the supplies this pin can see: on its net, or through a switch or a resistor; and the outputs of chips
        let mut v: Vec<f32> = volts_of(c.supply[net]).into_iter().collect();
        for (a, bb, _) in &c.links { if *a == net { v.extend(volts_of(c.supply[*bb])); } else if *bb == net { v.extend(volts_of(c.supply[*a])); } }
        let who = out_of[net].iter().filter(|x| !x.0.starts_with("board") && !x.1).filter_map(|x| x.2.map(|y| (x.0.clone(), y))).max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((_, y)) = &who { v.push(*y); }
        let top = v.into_iter().fold(0.0f32, f32::max);
        if top > io + 0.35 {
            let from = who.filter(|w| w.1 == top).map_or(String::new(), |w| format!(" from {}", w.0));
            add("BB-004", if top >= 4.5 { err } else { warn }, format!("{top} V{from} reaches board pin {}, which takes {io} V{}", q.name, if top >= 4.5 { ": this damages the FPGA" } else { "" }), at.clone());
        }
        if let Some(x) = &q.on_board { add("BB-014", info, format!("board pin {} is also the board's own {x}", q.name), at.clone()); }
        if q.port.is_none() { add("BB-015", warn, format!("board pin {} has no port of the design yet: choose one in the list of pins", q.name), at); }
        else if io < 3.0 && c.lamps.iter().any(|l| l.anode == net || l.cathode == net || c.links.iter().any(|x| (x.0 == net && (x.1 == l.anode || x.1 == l.cathode)) || (x.1 == net && (x.0 == l.anode || x.0 == l.cathode)))) {
            add("BB-013", warn, format!("board pin {} gives {io} V: an LED on it is dim or dark; a 3.3 V pin is better", q.name), vec![format!("board.{}", boards[i].key)]);
        }
    }

    // ---- loose ends
    for (net, l) in c.legs.iter().enumerate() {
        if l.len() != 1 || c.supply[net].is_some() || wired(net) { continue; }
        let (k, leg) = &l[0];
        let p = &d.parts[*k];
        // a chip's unused outputs, a display's unused segments and a DIP switch's unused switches may stay open; open inputs are reported above
        if matches!(p.kind.as_str(), "led" | "resistor") { add("BB-016", warn, format!("{}: {} is not connected", p.id, if p.kind == "led" { format!("the {leg}") } else { "one end".into() }), vec![p.id.clone()]); }
    }
    // ---- what lies on what: a body that covers another one, or a hole with a wire in it
    let g = art::Geo::new(d, b);
    let flat: Vec<(&Part, (f32, f32, f32, f32))> = d.parts.iter().filter_map(|p| g.body(p).map(|r| (p, r))).collect();
    for (i, (p, r)) in flat.iter().enumerate() {
        for (q, t) in &flat[i + 1..] {
            if r.0 + r.2 > t.0 + 12.0 && t.0 + t.2 > r.0 + 12.0 && r.1 + r.3 > t.1 + 12.0 && t.1 + t.3 > r.1 + 12.0 { add("BB-018", err, format!("{} and {} lie on each other", p.id, q.id), vec![p.id.clone(), q.id.clone()]); }
        }
        for w in &d.wires { for s in [&w.from, &w.to] {
            if let Some((x, y)) = g.text_at(s) { if x > r.0 && x < r.0 + r.2 && y > r.1 && y < r.1 + r.3 { add("BB-018", warn, format!("{} covers {}, where a wire ends: use another hole of the same column", p.id, super::words(s)), vec![p.id.clone(), s.clone()]); } }
        } }
    }
    // in a short circuit every colour is wrong
    for w in d.wires.iter().filter(|_| !c.errors.iter().any(|e| e.id == "BB-002")) {
        let v = Place::parse(&w.from).ok().and_then(|p| c.net_at(&p)).and_then(|n| c.supply[n]);
        if w.color == "red" && v == Some(0.0) { add("BB-017", info, format!("the red wire from {} is on ground: red is usual for +, black for ground", super::words(&w.from)), vec![w.from.clone()]); }
        if w.color == "black" && v.map_or(false, |v| v > 0.0) { add("BB-017", info, format!("the black wire from {} is on +: black is usual for ground, red for +", super::words(&w.from)), vec![w.from.clone()]); }
    }
    for m in &c.modules {
        let p = &d.parts[m.0];
        if volts_of(c.supply[m.1[0]]).is_none() || c.supply[m.1[1]] != Some(0.0) { add("BB-010", err, format!("{} has no supply: join VCC to + and GND to ground", p.id), vec![p.id.clone()]); }
    }
    o.sort_by_key(|x| match x.sev { Sev::Error => 0, Sev::Warning => 1, _ => 2 });
    o
}

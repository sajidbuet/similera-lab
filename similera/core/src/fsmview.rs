// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-04 (report 64, row S2): the state machines of a design, read from its sources, for the State Machine viewer. No GUI types.
// Why the sources and not Yosys (probe 2026-12-08, docs/research/measurements/v2-next/n04-check.md): after `read_slang` the design is one
// flattened module, the netlist keeps no enum names, and `fsm_detect` does not report MINI-CPU's control unit (its state register also drives an
// output port, as lab designs often do). The names, conditions and lines students wrote are in the source.
// What is recognised (a scan of common coding styles, not a parser):
// - a state register X: assigned with `<=` in a clocked block (`always_ff`, or `always @(posedge|negedge ...)`) and the selector of a `case (X)`;
// - two-process style: the clocked block does `X <= N` (N the next-state signal), a combinational block has `case (X)` assigning N;
//   one-process style: the clocked block has `case (X)` assigning X itself;
// - state names: the enum type of X (enums.rs), else the labels of the case items (localparam names or numbers);
// - transitions: every path through `if`/`else`, nested `case` and `begin`/`end` inside each case item gives (conditions, target); an
//   assignment before the `case` (`N = X;`) is the target of paths that assign nothing (the machine stays); `default:` covers the states
//   that have no item of their own;
// - reset: `if (<cond>) X <= S;` at the top of the clocked block; enable: `else if (<cond>) X <= N;`.
// Not recognised: next-state logic in functions or tasks, `generate`, `assign N = ...` with `?:`, states held in arrays or structs, more than
// one state assignment per path that depend on each other. What is not understood is listed in `notes`, never guessed.
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Edge { pub from: String, pub to: String, pub cond: String, pub line: usize }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fsm {
    pub module: String,
    pub file: String,
    /// the state register and the next-state signal (None in the one-process style)
    pub state: String,
    pub next: Option<String>,
    /// state names with their value (when known) and the line of their case item (0 = none)
    pub states: Vec<(String, Option<u64>, usize)>,
    pub reset: Option<(String, String)>,
    pub enable: Option<String>,
    pub edges: Vec<Edge>,
    /// the line of the `case (X)` that holds the transitions
    pub line: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Tok { s: String, line: usize }

fn is_id_start(c: char) -> bool { c.is_ascii_alphabetic() || c == '_' || c == '\\' }
fn is_id(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }
fn ident(s: &str) -> bool { s.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') }

fn tokenize(t: &str) -> Vec<Tok> {
    let cs: Vec<char> = crate::simnet::strip_comments(t).chars().collect();
    let mut out = vec![];
    let (mut i, mut line) = (0, 1);
    while i < cs.len() {
        let c = cs[i];
        if c == '\n' { line += 1; i += 1; continue; }
        if c.is_whitespace() { i += 1; continue; }
        let s = i;
        if c == '"' { i += 1; while i < cs.len() && cs[i] != '"' && cs[i] != '\n' { i += 1; } i = (i + 1).min(cs.len()); }
        else if is_id_start(c) || c == '`' { i += 1; while i < cs.len() && is_id(cs[i]) { i += 1; } while i + 1 < cs.len() && cs[i] == ':' && cs[i + 1] == ':' { i += 2; while i < cs.len() && is_id(cs[i]) { i += 1; } } }
        else if c.is_ascii_digit() || c == '\'' { i += 1; while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '\'' || cs[i] == '_' || cs[i] == '?') { i += 1; } }
        else {
            // two-character operators
            let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
            let three: String = cs[i..(i + 3).min(cs.len())].iter().collect();
            if ["===", "!==", "<<<", ">>>"].contains(&three.as_str()) { i += 3; }
            else if ["<=", ">=", "==", "!=", "&&", "||", "<<", ">>", "+:", "-:", "::"].contains(&two.as_str()) { i += 2; }
            else { i += 1; }
        }
        out.push(Tok { s: cs[s..i].iter().collect(), line });
    }
    out
}

/// Tokens back to text: spaces around operators, none inside brackets or after a macro tick.
fn text_of(t: &[Tok]) -> String {
    let mut s = String::new();
    for (k, x) in t.iter().enumerate() {
        let call = x.s == "(" && k > 0 && ident(&t[k - 1].s) && !matches!(t[k - 1].s.as_str(), "if" | "case" | "and" | "or" | "not");
        let tight_before = matches!(x.s.as_str(), ")" | "]" | "," | ";" | "[") || k == 0 || call;
        let prev = if k > 0 { t[k - 1].s.as_str() } else { "" };
        let tight_after_prev = matches!(prev, "(" | "[" | "!" | "~" | "`");
        if !tight_before && !tight_after_prev && !s.is_empty() { s.push(' '); }
        s.push_str(&x.s);
    }
    s
}

/// Index after the bracket that closes the one at `i` (`(`, `[`, `{`).
fn close(t: &[Tok], i: usize) -> usize {
    let (o, c) = match t[i].s.as_str() { "(" => ("(", ")"), "[" => ("[", "]"), _ => ("{", "}") };
    let mut d = 0i32;
    let mut k = i;
    while k < t.len() { if t[k].s == o { d += 1; } else if t[k].s == c { d -= 1; if d == 0 { return k + 1; } } k += 1; }
    t.len()
}

/// One path through a block: its conditions and the value the target got last (None: not assigned on this path).
#[derive(Clone, Debug)]
struct Path { conds: Vec<String>, target: Option<(String, usize)> }

struct Walker<'a> { t: &'a [Tok], target: &'a str, notes: Vec<String> }

impl<'a> Walker<'a> {
    /// Runs the statement at `i` on every path; returns the index after it.
    fn stmt(&mut self, i: usize, paths: Vec<Path>) -> (usize, Vec<Path>) {
        let t = self.t;
        if i >= t.len() { return (i, paths); }
        let w = t[i].s.as_str();
        match w {
            "begin" => {
                let mut k = i + 1;
                if t.get(k).map_or(false, |x| x.s == ":") { k += 2; }
                let mut ps = paths;
                while k < t.len() && t[k].s != "end" { let (n, p) = self.stmt(k, ps); ps = p; if n == k { k += 1; } else { k = n; } }
                k += 1;
                if t.get(k).map_or(false, |x| x.s == ":") { k += 2; }
                (k, ps)
            }
            "if" => {
                let Some(o) = t.get(i + 1).filter(|x| x.s == "(").map(|_| i + 1) else { return (i + 1, paths) };
                let e = close(t, o);
                let cond = text_of(&t[o + 1..e - 1]);
                let yes: Vec<Path> = paths.iter().cloned().map(|mut p| { p.conds.push(cond.clone()); p }).collect();
                let no: Vec<Path> = paths.into_iter().map(|mut p| { p.conds.push(neg(&cond)); p }).collect();
                let (after_then, mut out) = self.stmt(e, yes);
                if t.get(after_then).map_or(false, |x| x.s == "else") {
                    let (after_else, ps) = self.stmt(after_then + 1, no);
                    out.extend(ps);
                    (after_else, out)
                } else { out.extend(no); (after_then, out) }
            }
            "unique" | "unique0" | "priority" => self.stmt(i + 1, paths),
            "case" | "casez" | "casex" => {
                let Some(o) = t.get(i + 1).filter(|x| x.s == "(").map(|_| i + 1) else { return (i + 1, paths) };
                let e = close(t, o);
                let sel = text_of(&t[o + 1..e - 1]);
                let items = case_items(t, e);
                let mut out = vec![];
                let mut others: Vec<String> = vec![];
                let mut has_default = false;
                let end = items.last().map_or(e, |x| x.2);
                for (labels, body, _) in &items {
                    let cond = if labels.is_empty() { has_default = true; if others.is_empty() { String::new() } else { neg(&others.iter().map(|l| format!("{sel} == {l}")).collect::<Vec<_>>().join(" || ")) } }
                        else { labels.iter().map(|l| format!("{sel} == {l}")).collect::<Vec<_>>().join(" || ") };
                    let ps: Vec<Path> = paths.iter().cloned().map(|mut p| { if !cond.is_empty() { p.conds.push(cond.clone()); } p }).collect();
                    let (_, r) = self.stmt(*body, ps);
                    out.extend(r);
                    others.extend(labels.iter().cloned());
                }
                if !has_default {
                    let cond = neg(&others.iter().map(|l| format!("{sel} == {l}")).collect::<Vec<_>>().join(" || "));
                    out.extend(paths.into_iter().map(|mut p| { p.conds.push(cond.clone()); p }));
                }
                let mut k = end;
                while k < t.len() && t[k].s != "endcase" { k += 1; }
                (k + 1, out)
            }
            ";" => (i + 1, paths),
            "for" | "while" | "repeat" | "foreach" => {
                self.notes.push(format!("line {}: a `{w}` loop is not followed", t[i].line));
                let e = if t.get(i + 1).map_or(false, |x| x.s == "(") { close(t, i + 1) } else { i + 1 };
                let (n, _) = self.stmt(e, paths.clone());
                (n, paths)
            }
            _ => {
                // an assignment `lhs = expr;` / `lhs <= expr;`, or any other statement up to its `;`
                let mut k = i;
                let mut d = 0i32;
                while k < t.len() { match t[k].s.as_str() { "(" | "[" | "{" => d += 1, ")" | "]" | "}" => d -= 1, ";" if d <= 0 => break, _ => {} } k += 1; }
                let s = &t[i..k];
                let eq = s.iter().position(|x| x.s == "=" || x.s == "<=");
                if let Some(q) = eq {
                    if q == 1 && s[0].s == self.target {
                        let v = text_of(&s[q + 1..]);
                        let line = s[0].line;
                        return (k + 1, paths.into_iter().map(|mut p| { p.target = Some((v.clone(), line)); p }).collect());
                    }
                    if q > 1 && s[0].s == self.target && s[1].s == "[" { self.notes.push(format!("line {}: part of {} is assigned; not followed", s[0].line, self.target)); }
                }
                (k + 1, paths)
            }
        }
    }
}

/// The items of a case statement that starts after its `)` at `i`: (labels, index of the item's statement, index after it). Empty labels = default.
fn case_items(t: &[Tok], i: usize) -> Vec<(Vec<String>, usize, usize)> {
    let mut out = vec![];
    let mut k = i;
    while k < t.len() && t[k].s != "endcase" {
        // labels up to the `:` at depth 0
        let mut labels = vec![];
        let mut cur: Vec<Tok> = vec![];
        let mut d = 0i32;
        let start = k;
        while k < t.len() {
            match t[k].s.as_str() {
                "(" | "[" | "{" => d += 1,
                ")" | "]" | "}" => d -= 1,
                ":" if d == 0 => break,
                "," if d == 0 => { labels.push(text_of(&cur)); cur.clear(); k += 1; continue; }
                "endcase" => return out,
                _ => {}
            }
            cur.push(t[k].clone());
            k += 1;
        }
        if k >= t.len() { break; }
        if !cur.is_empty() { labels.push(text_of(&cur)); }
        if labels.len() == 1 && labels[0] == "default" { labels.clear(); }
        if start == k { k += 1; continue; }
        let body = k + 1;
        let end = skip_stmt(t, body);
        out.push((labels, body, end));
        k = end;
    }
    out
}

/// Index after the statement at `i` (without running it).
fn skip_stmt(t: &[Tok], i: usize) -> usize {
    if i >= t.len() { return i; }
    match t[i].s.as_str() {
        "begin" => { let mut d = 0; let mut k = i; while k < t.len() { match t[k].s.as_str() { "begin" => d += 1, "end" => { d -= 1; if d == 0 { k += 1; if t.get(k).map_or(false, |x| x.s == ":") { k += 2; } return k; } } _ => {} } k += 1; } t.len() }
        "if" => { let e = if t.get(i + 1).map_or(false, |x| x.s == "(") { close(t, i + 1) } else { i + 1 }; let a = skip_stmt(t, e); if t.get(a).map_or(false, |x| x.s == "else") { skip_stmt(t, a + 1) } else { a } }
        "case" | "casez" | "casex" => { let mut d = 0; let mut k = i; while k < t.len() { match t[k].s.as_str() { "case" | "casez" | "casex" => d += 1, "endcase" => { d -= 1; if d == 0 { return k + 1; } } _ => {} } k += 1; } t.len() }
        "unique" | "unique0" | "priority" => skip_stmt(t, i + 1),
        ";" => i + 1,
        _ => { let mut k = i; let mut d = 0i32; while k < t.len() { match t[k].s.as_str() { "(" | "[" | "{" => d += 1, ")" | "]" | "}" => d -= 1, ";" if d <= 0 => return k + 1, _ => {} } k += 1; } t.len() }
    }
}

/// An `always` block: (clocked, index of its statement, index after it).
fn always_blocks(t: &[Tok], from: usize, to: usize) -> Vec<(bool, usize, usize)> {
    let mut out = vec![];
    let mut k = from;
    while k < to {
        let w = t[k].s.as_str();
        if matches!(w, "always" | "always_ff" | "always_comb" | "always_latch") {
            let mut s = k + 1;
            let mut clocked = w == "always_ff";
            if t.get(s).map_or(false, |x| x.s == "@") {
                s += 1;
                if t.get(s).map_or(false, |x| x.s == "(") { let e = close(t, s); clocked |= t[s..e].iter().any(|x| x.s == "posedge" || x.s == "negedge"); s = e; } else { s += 1; }
            }
            let e = skip_stmt(t, s);
            out.push((clocked, s, e.min(to)));
            k = e;
        } else { k += 1; }
    }
    out
}

/// The first `case (X)` statement in [from, to): index of `case`.
fn find_case_on(t: &[Tok], from: usize, to: usize, x: &str) -> Option<usize> {
    (from..to.min(t.len())).find(|&k| matches!(t[k].s.as_str(), "case" | "casez" | "casex") && t.get(k + 1).map_or(false, |y| y.s == "(") && t.get(k + 2).map_or(false, |y| y.s == x) && t.get(k + 3).map_or(false, |y| y.s == ")"))
}

/// The state machines of a project: `docs` are (file name, text) of the design files (headers included for enum types).
pub fn extract(docs: &[(String, String)]) -> Vec<Fsm> {
    let texts: Vec<&str> = docs.iter().map(|d| d.1.as_str()).collect();
    let enums = crate::enums::scan(&texts);
    let mut out = vec![];
    for (file, text) in docs {
        let t = tokenize(text);
        let mut i = 0;
        while i < t.len() {
            if t[i].s != "module" { i += 1; continue; }
            let Some(module) = t.get(i + 1).map(|x| x.s.clone()) else { break };
            let end = (i..t.len()).find(|&k| t[k].s == "endmodule").unwrap_or(t.len());
            // localparam / parameter values (for numbered states)
            let mut params: HashMap<String, String> = HashMap::new();
            for k in i..end { if (t[k].s == "localparam" || t[k].s == "parameter") && k + 1 < end {
                let mut j = k + 1;
                while j < end && t[j].s != ";" { if ident(&t[j].s) && t.get(j + 1).map_or(false, |x| x.s == "=") { if let Some(v) = t.get(j + 2) { params.insert(t[j].s.clone(), v.s.clone()); } } j += 1; }
            } }
            let blocks = always_blocks(&t, i, end);
            for &(clocked, s, e) in blocks.iter().filter(|b| b.0) {
                // candidate registers: `X <= ...` in this clocked block
                let mut regs: Vec<String> = vec![];
                for k in s..e { if t[k].s == "<=" && k > 0 && ident(&t[k - 1].s) && !regs.contains(&t[k - 1].s) && (k < 2 || t[k - 2].s != "]") { regs.push(t[k - 1].s.clone()); } }
                let _ = clocked;
                for x in regs {
                    if out.iter().any(|f: &Fsm| f.module == module && f.state == x) { continue; }
                    // the value X gets in the clocked block: an identifier that is not a state constant is the next-state signal
                    let mut next: Option<String> = None;
                    let mut reset: Option<(String, String)> = None;
                    let mut enable: Option<String> = None;
                    let mut w = Walker { t: &t, target: &x, notes: vec![] };
                    let (_, paths) = w.stmt(s, vec![Path { conds: vec![], target: None }]);
                    let table = enums.table(&module, &x);
                    let is_const = |v: &str| -> bool { table.as_ref().map_or(false, |tb| tb.iter().any(|(_, n)| n == v)) || params.contains_key(v) || v.chars().next().map_or(false, |c| c.is_ascii_digit() || c == '\'') };
                    for p in &paths {
                        let Some((v, _)) = &p.target else { continue };
                        if ident(v) && !is_const(v) && *v != x && !v.contains(' ') { next = Some(v.clone()); }
                        // X <= rst ? S0 : N;
                        if let Some((c, rest)) = v.split_once(" ? ") { if let Some((a, b)) = rest.split_once(" : ") {
                            if is_const(a.trim()) && ident(b.trim()) && !b.trim().contains(' ') { next = Some(b.trim().to_string()); reset = Some((c.trim().to_string(), a.trim().to_string())); }
                        } }
                    }
                    for p in &paths {
                        let Some((v, _)) = &p.target else { continue };
                        let names_x = |c: &str| tokenize(c).iter().any(|tk| tk.s == x);
                        if is_const(v) && p.conds.len() == 1 && reset.is_none() && !p.conds[0].starts_with("!(") && !names_x(&p.conds[0]) { reset = Some((p.conds[0].clone(), v.clone())); }
                        if Some(v) == next.as_ref() && !p.conds.is_empty() {
                            let last = p.conds.last().unwrap();
                            if !last.starts_with("!(") { enable = Some(last.clone()); }
                        }
                    }
                    // where the transitions are: a case on X assigning N in a combinational block (two processes), or assigning X here (one process)
                    let (target, region) = match &next {
                        Some(n) => {
                            let comb = blocks.iter().find(|b| !b.0 && find_case_on(&t, b.1, b.2, &x).is_some() && t[b.1..b.2].iter().any(|y| y.s == *n));
                            match comb { Some(b) => (n.clone(), (b.1, b.2)), None => continue }
                        }
                        None => { if find_case_on(&t, s, e, &x).is_none() { continue; } (x.clone(), (s, e)) }
                    };
                    let Some(ci) = find_case_on(&t, region.0, region.1, &x) else { continue };
                    // what the target holds before the case: assignments in the block before the case statement
                    let mut pre: Option<(String, usize)> = None;
                    let mut k = region.0;
                    while k < ci && target != x { if t[k].s == target && t.get(k + 1).map_or(false, |y| y.s == "=" || y.s == "<=") { let e2 = (k..ci).find(|&q| t[q].s == ";").unwrap_or(ci); pre = Some((text_of(&t[k + 2..e2]), t[k].line)); k = e2; } k += 1; }
                    let ce = close(&t, ci + 1);
                    let items = case_items(&t, ce);
                    let mut w = Walker { t: &t, target: &target, notes: vec![] };
                    let mut fsm = Fsm { module: module.clone(), file: file.clone(), state: x.clone(), next: if target == x { None } else { Some(target.clone()) }, reset, enable, line: t[ci].line, ..Default::default() };
                    // the state names: the enum, else the case labels
                    match &table {
                        Some(tb) => for (v, n) in tb.iter() { fsm.states.push((n.clone(), Some(*v), 0)); },
                        None => for (labels, _, _) in &items { for l in labels { if !fsm.states.iter().any(|s| s.0 == *l) { fsm.states.push((l.clone(), params.get(l).and_then(|v| num(v)), 0)); } } },
                    }
                    let name_of = |v: &str, st: &[(String, Option<u64>, usize)]| -> String {
                        if v == x { return String::from("="); }
                        if st.iter().any(|s| s.0 == v) { return v.to_string(); }
                        if let Some(n) = num(v) { if let Some(s) = st.iter().find(|s| s.1 == Some(n)) { return s.0.clone(); } }
                        v.to_string()
                    };
                    let mut alts: Vec<Alt> = vec![];
                    let mut covered: Vec<String> = vec![];
                    let mut default_item: Option<usize> = None;
                    for (idx, (labels, body, _)) in items.iter().enumerate() {
                        if labels.is_empty() { default_item = Some(idx); continue; }
                        let (_, ps) = w.stmt(*body, vec![Path { conds: vec![], target: pre.clone() }]);
                        for l in labels {
                            let from = name_of(l, &fsm.states);
                            if let Some(s) = fsm.states.iter_mut().find(|s| s.0 == from) { s.2 = t[*body].line; }
                            covered.push(from.clone());
                            add_edges(&mut alts, &fsm.states, &from, &ps, &name_of);
                        }
                    }
                    let rest: Vec<String> = fsm.states.iter().map(|s| s.0.clone()).filter(|n| !covered.contains(n)).collect();
                    match default_item {
                        Some(d) => {
                            let (_, ps) = w.stmt(items[d].1, vec![Path { conds: vec![], target: pre.clone() }]);
                            for from in &rest { add_edges(&mut alts, &fsm.states, from, &ps, &name_of); }
                        }
                        None => for from in &rest {
                            let ps = vec![Path { conds: vec![], target: pre.clone() }];
                            add_edges(&mut alts, &fsm.states, from, &ps, &name_of);
                        },
                    }
                    fsm.edges = alts.into_iter().map(|a| Edge { cond: simplify(a.2), from: a.0, to: a.1, line: a.3 }).collect();
                    fsm.notes = w.notes;
                    // targets that have no case item of their own (handled outside the case statement): listed, their transitions not guessed
                    let targets: Vec<String> = fsm.edges.iter().map(|e| e.to.clone()).collect();
                    for to in targets {
                        if !fsm.states.iter().any(|s| s.0 == to) && (params.contains_key(&to) || table.as_ref().map_or(false, |tb| tb.iter().any(|(_, n)| *n == to))) {
                            fsm.notes.push(format!("{to} has no item in the case statement at line {}: its transitions were not found", fsm.line));
                            fsm.states.push((to.clone(), params.get(&to).and_then(|v| num(v)), 0));
                        }
                    }
                    // a register that only selects (no transition to another state) is not a state machine
                    if !fsm.edges.iter().any(|e| e.from != e.to) { continue; }
                    if fsm.states.len() >= 2 { out.push(fsm); }
                }
            }
            i = end + 1;
        }
    }
    out
}

fn num(v: &str) -> Option<u64> {
    let s = v.replace('_', "");
    match s.find('\'') {
        None => s.parse().ok(),
        Some(p) => {
            let r = s[p + 1..].trim_start_matches(['s', 'S']);
            let (radix, d) = match r.chars().next()? { 'd' | 'D' => (10, &r[1..]), 'h' | 'H' => (16, &r[1..]), 'b' | 'B' => (2, &r[1..]), 'o' | 'O' => (8, &r[1..]), _ => (10, r) };
            u64::from_str_radix(d, radix).ok()
        }
    }
}

/// The negation of a condition: `!(c)`, or `c` again for `!(c)` and `!c` (a double negation is removed).
pub fn neg(c: &str) -> String {
    let c = c.trim();
    if let Some(inner) = c.strip_prefix("!(").and_then(|r| r.strip_suffix(')')) {
        // only when the parentheses wrap the whole rest
        let mut d = 1i32;
        let whole = inner.chars().all(|ch| { if ch == '(' { d += 1; } else if ch == ')' { d -= 1; } d > 0 });
        if whole { return inner.to_string(); }
    }
    if let Some(r) = c.strip_prefix('!') { if !r.starts_with('(') && !r.starts_with('=') && r.chars().all(|ch| is_id(ch) || ch == '.' || ch == '`') { return r.to_string(); } }
    if !c.is_empty() && c.chars().all(|ch| is_id(ch) || ch == '.' || ch == '`') { return format!("!{c}"); }
    // one comparison at the top level (no &&, ||, ?:): the opposite comparison
    let t = tokenize(c);
    let mut d = 0i32;
    let mut at: Vec<usize> = vec![];
    for (k, x) in t.iter().enumerate() {
        match x.s.as_str() { "(" | "[" | "{" => d += 1, ")" | "]" | "}" => d -= 1, "&&" | "||" | "?" | "===" | "!==" if d == 0 => return format!("!({c})"), "==" | "!=" | "<" | ">" | "<=" | ">=" if d == 0 => at.push(k), _ => {} }
    }
    if at.len() == 1 {
        let k = at[0];
        let op = match t[k].s.as_str() { "==" => "!=", "!=" => "==", "<" => ">=", ">=" => "<", ">" => "<=", _ => ">" };
        return format!("{} {op} {}", text_of(&t[..k]), text_of(&t[k + 1..]));
    }
    format!("!({c})")
}

/// (from, to, the condition lists of the paths that take this transition, line)
type Alt =(String, String, Vec<Vec<String>>, usize);

/// Adds the transitions of the paths of one state; paths that assign nothing (or assign the state itself) stay; paths to the same target are
/// alternatives of one transition.
fn add_edges(alts: &mut Vec<Alt>, states: &[(String, Option<u64>, usize)], from: &str, ps: &[Path], name_of: &dyn Fn(&str, &[(String, Option<u64>, usize)]) -> String) {
    for p in ps {
        let (to, line) = match &p.target { None => (from.to_string(), 0), Some((v, l)) => { let n = name_of(v, states); (if n == "=" { from.to_string() } else { n }, *l) } };
        match alts.iter_mut().find(|a| a.0 == from && a.1 == to) {
            Some(a) => { if !a.2.contains(&p.conds) { a.2.push(p.conds.clone()); } if a.3 == 0 { a.3 = line; } }
            None => alts.push((from.to_string(), to, vec![p.conds.clone()], line)),
        }
    }
}

/// A condition term inside `&&`: parenthesised when it holds a lower-precedence operator.
fn term(c: &str) -> String { if (c.contains(" || ") || c.contains(" ? ")) && !(c.starts_with("!(") || c.starts_with('(')) { format!("({c})") } else { c.to_string() } }

/// The text of a transition's condition: the alternatives joined by `||`, after merging pairs that differ only in a last term and its negation
/// (`a && c` with `a && !(c)` is `a`); an empty alternative means always.
fn simplify(mut alts: Vec<Vec<String>>) -> String {
    loop {
        let mut merged = false;
        'outer: for i in 0..alts.len() {
            for j in 0..alts.len() {
                if i == j || alts[i].len() != alts[j].len() || alts[i].is_empty() { continue; }
                // equal but at one position, where one has c and the other its negation
                let diff: Vec<usize> = (0..alts[i].len()).filter(|&k| alts[i][k] != alts[j][k]).collect();
                if diff.len() == 1 && alts[j][diff[0]] == neg(&alts[i][diff[0]]) {
                    let mut keep = alts[i].clone(); keep.remove(diff[0]);
                    let (a, b) = (i.max(j), i.min(j));
                    alts.remove(a); alts.remove(b);
                    if !alts.contains(&keep) { alts.push(keep); }
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged { break; }
    }
    if alts.iter().any(|a| a.is_empty()) { return String::new(); }
    let one = |a: &Vec<String>| a.iter().map(|c| term(c)).collect::<Vec<_>>().join(" && ");
    if alts.len() == 1 { return one(&alts[0]); }
    alts.iter().map(|a| { let s = one(a); if a.len() > 1 || s.contains(" || ") { format!("({s})") } else { s } }).collect::<Vec<_>>().join(" || ")
}

impl Fsm {
    /// The transitions out of a state, the ones to other states first.
    pub fn out_of(&self, s: &str) -> Vec<&Edge> {
        let mut v: Vec<&Edge> = self.edges.iter().filter(|e| e.from == s).collect();
        v.sort_by_key(|e| (e.to == e.from) as u8);
        v
    }
    /// The reset state's name, if found.
    pub fn reset_state(&self) -> Option<&str> { self.reset.as_ref().map(|r| r.1.as_str()) }
}

/// The design files of a project (headers included), as (name, text).
pub fn project_docs(p: &crate::project::Project) -> Vec<(String, String)> {
    p.docs.iter().filter(|d| d.kind == crate::project::Kind::Design || d.name.ends_with(".svh") || d.name.ends_with(".vh")).map(|d| (d.name.clone(), d.text.clone())).collect()
}

pub fn to_json(v: &[Fsm]) -> serde_json::Value {
    serde_json::json!({ "format": 1, "machines": v.iter().map(|f| serde_json::json!({
        "module": f.module, "file": f.file, "line": f.line, "state": f.state, "next": f.next,
        "states": f.states.iter().map(|s| serde_json::json!({ "name": s.0, "value": s.1, "line": s.2 })).collect::<Vec<_>>(),
        "reset": f.reset.as_ref().map(|r| serde_json::json!({ "when": r.0, "state": r.1 })), "enable": f.enable,
        "transitions": f.edges.iter().map(|e| serde_json::json!({ "from": e.from, "to": e.to, "when": e.cond, "line": e.line })).collect::<Vec<_>>(),
        "notes": f.notes,
    })).collect::<Vec<_>>() })
}

/// `similera-cli fsm <project-dir> [--json]`: exit 0 when at least one state machine was found, 1 when none, 2 usage.
pub fn cli(a: &[String]) -> i32 {
    let Some(dir) = a.first().filter(|n| !n.starts_with("--")) else { eprintln!("usage: similera-cli fsm <project-dir> [--json]"); return 2 };
    let p = match crate::project::Project::load(std::path::Path::new(dir)) { Ok(p) => p, Err(e) => { eprintln!("{e}"); return 2 } };
    let v = extract(&project_docs(&p));
    if a.iter().any(|x| x == "--json") { println!("{}", serde_json::to_string_pretty(&to_json(&v)).unwrap_or_default()); return if v.is_empty() { 1 } else { 0 }; }
    if v.is_empty() { println!("no state machine found (a case on a register that a clocked block assigns)"); return 1; }
    for f in &v {
        println!("{} ({}:{}): state {}{}{}{}", f.module, f.file, f.line, f.state, f.next.as_ref().map_or(String::new(), |n| format!(", next {n}")),
            f.reset.as_ref().map_or(String::new(), |r| format!(", reset to {} when {}", r.1, r.0)), f.enable.as_ref().map_or(String::new(), |e| format!(", moves when {e}")));
        println!("  states: {}", f.states.iter().map(|s| s.0.clone()).collect::<Vec<_>>().join(", "));
        for e in &f.edges { println!("  {} -> {}{}", e.from, e.to, if e.cond.is_empty() { String::new() } else { format!("  when {}", e.cond) }); }
        for n in &f.notes { println!("  note: {n}"); }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: &str, t: &str) -> (String, String) { (n.to_string(), t.to_string()) }

    const MINI_CTRL: &str = include_str!("../tests/fixtures/mini-cpu/mini_ctrl.sv");
    const MINI_DEFS: &str = include_str!("../tests/fixtures/mini-cpu/mini_defs.svh");

    fn edge<'a>(f: &'a Fsm, a: &str, b: &str) -> Option<&'a Edge> { f.edges.iter().find(|e| e.from == a && e.to == b) }

    #[test]
    fn mini_cpu_control_unit_two_process_enum() {
        let v = extract(&[d("mini_defs.svh", MINI_DEFS), d("mini_ctrl.sv", MINI_CTRL)]);
        assert_eq!(v.len(), 1, "{v:#?}");
        let f = &v[0];
        assert_eq!((f.module.as_str(), f.state.as_str(), f.next.as_deref()), ("mini_ctrl", "state", Some("next")));
        assert_eq!(f.states.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), vec!["S_FETCH", "S_DECODE", "S_EXEC", "S_HALT"]);
        assert_eq!(f.reset, Some(("rst".to_string(), "S_FETCH".to_string())));
        assert_eq!(f.enable.as_deref(), Some("ce"));
        assert_eq!(edge(f, "S_FETCH", "S_DECODE").map(|e| e.cond.as_str()), Some(""), "{:#?}", f.edges);
        assert_eq!(edge(f, "S_DECODE", "S_EXEC").map(|e| e.cond.as_str()), Some(""));
        assert_eq!(edge(f, "S_EXEC", "S_HALT").map(|e| e.cond.as_str()), Some("op == `OP_HLT"));
        assert_eq!(edge(f, "S_EXEC", "S_FETCH").map(|e| e.cond.as_str()), Some("op != `OP_HLT"));
        assert_eq!(edge(f, "S_HALT", "S_HALT").map(|e| e.cond.as_str()), Some(""), "the default item covers S_HALT: it stays");
        assert_eq!(f.edges.len(), 5, "{:#?}", f.edges);
        assert!(f.states.iter().find(|s| s.0 == "S_EXEC").unwrap().2 > 0, "the case item's line");
    }

    #[test]
    fn one_process_verilog_with_localparams_and_a_stay_by_default() {
        let src = "module det(input clk, input rst, input x, output reg y);\n\
            localparam IDLE = 2'd0, GOT1 = 2'd1, GOT11 = 2'd2;\n\
            reg [1:0] st;\n\
            always @(posedge clk) begin\n\
              if (rst) st <= IDLE;\n\
              else begin\n\
                case (st)\n\
                  IDLE:  if (x) st <= GOT1;\n\
                  GOT1:  if (x) st <= GOT11; else st <= IDLE;\n\
                  GOT11: if (!x) st <= IDLE;\n\
                  default: st <= IDLE;\n\
                endcase\n\
              end\n\
            end\n\
            always @(posedge clk) y <= (st == GOT11);\n\
            endmodule\n";
        let v = extract(&[d("det.v", src)]);
        assert_eq!(v.len(), 1, "{v:#?}");
        let f = &v[0];
        assert_eq!((f.state.as_str(), f.next.as_deref()), ("st", None));
        assert_eq!(f.states.iter().map(|s| (s.0.as_str(), s.1)).collect::<Vec<_>>(), vec![("IDLE", Some(0)), ("GOT1", Some(1)), ("GOT11", Some(2))]);
        assert_eq!(edge(f, "IDLE", "GOT1").map(|e| e.cond.as_str()), Some("x"));
        assert_eq!(edge(f, "IDLE", "IDLE").map(|e| e.cond.as_str()), Some("!x"), "no assignment: it stays");
        assert_eq!(edge(f, "GOT1", "IDLE").map(|e| e.cond.as_str()), Some("!x"));
        assert_eq!(edge(f, "GOT11", "IDLE").map(|e| e.cond.as_str()), Some("!x"));
        assert_eq!(edge(f, "GOT11", "GOT11").map(|e| e.cond.as_str()), Some("x"), "a double negation is removed");
        assert_eq!(super::simplify(vec![vec!["a".into(), "b".into()], vec!["!a".into(), "b".into()]]), "b", "complement at any position");
        assert_eq!(f.reset, Some(("rst".to_string(), "IDLE".to_string())));
    }

    #[test]
    fn nested_case_and_numbers_as_targets() {
        let src = "module m(input logic clk, rst, input logic [1:0] cmd);\n\
            typedef enum logic [1:0] {A, B, C} s_t; s_t s, n;\n\
            always_ff @(posedge clk) s <= rst ? A : n;\n\
            always_comb begin\n\
              n = s;\n\
              unique case (s)\n\
                A: case (cmd) 2'd1: n = B; 2'd2: n = C; default: ; endcase\n\
                B, C: n = 2'd0;\n\
              endcase\n\
            end\n\
            endmodule\n";
        let v = extract(&[d("m.sv", src)]);
        assert_eq!(v.len(), 1, "{v:#?}");
        let f = &v[0];
        assert_eq!(f.next.as_deref(), Some("n"));
        assert_eq!(edge(f, "A", "B").map(|e| e.cond.as_str()), Some("cmd == 2'd1"));
        assert_eq!(edge(f, "A", "C").map(|e| e.cond.as_str()), Some("cmd == 2'd2"));
        assert_eq!(edge(f, "A", "A").map(|e| e.cond.as_str()), Some("!(cmd == 2'd1 || cmd == 2'd2)"));
        assert_eq!(edge(f, "B", "A").map(|e| e.cond.as_str()), Some(""), "2'd0 is A");
        assert_eq!(edge(f, "C", "A").map(|e| e.cond.as_str()), Some(""));
        assert_eq!(f.reset, Some(("rst".to_string(), "A".to_string())), "the ?: form");
    }

    #[test]
    fn a_counter_is_not_a_state_machine() {
        let src = "module c(input clk, output reg [3:0] q); always @(posedge clk) q <= q + 1; endmodule\n";
        assert!(extract(&[d("c.v", src)]).is_empty());
    }
}

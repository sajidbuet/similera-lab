// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Plain-language explanations of the messages (spec 43, GS-2 and GS-3). The text lives in `explanations.md` (own words, student level) and is
// compiled into the program; this module parses it and looks entries up by `ID/key`, by id or by key. Unknown ids give `None`, never a panic.
use crate::messages::Msg;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Explanation {
    pub id: String,
    pub key: String,
    pub title: String,
    pub what: String,
    pub why: String,
    pub fix: String,
    pub example: String,
    pub see: Vec<String>,
    /// one line shown under the message in the Messages panel and in the command-line output (may be empty)
    pub hint: String,
}

const TEXT: &str = include_str!("../explanations.md");

/// `(id, key)` pairs raised outside `messages.rs` and `pack::PCK_ROWS`: the pin checks of `board.rs` and the script refusal of `exec.rs`.
pub const OTHER_KEYS: &[(&str, &str)] = &[
    ("PIN-001", "pin-unassigned"), ("PIN-002", "pin-duplicate"), ("PIN-003", "pin-direction"), ("PIN-004", "pin-not-on-board"), ("PIN-005", "port-unknown"), ("PIN-006", "port-range-offset"),
    ("PIN-007", "pin-file-line"), ("PIN-008", "pin-setting"), ("PIN-009", "pin-voltage"),
    ("FLW-002", "cmd-metachar"),
    ("SIM-001", "tb-hierarchical"), ("SIM-002", "netlist-mismatch"), ("SIM-003", "signal-absent"), ("SIM-004", "vcd-too-large"),
];

const FIELDS: [&str; 7] = ["title", "what", "why", "fix", "example", "see", "hint"];

/// Parses the text of `explanations.md`. `## ID key` starts an entry; a field starts at column 0 with `name:` and continues on the lines that
/// follow (continuation lines are joined with a space, except `example`, which keeps its line breaks and drops two columns of indent).
pub fn parse(text: &str) -> Vec<Explanation> {
    let mut out: Vec<Explanation> = Vec::new();
    let mut cur: Option<Explanation> = None;
    let mut field: Option<&'static str> = None;
    let mut see_raw = String::new();
    let flush = |cur: &mut Option<Explanation>, see: &mut String, out: &mut Vec<Explanation>| {
        if let Some(mut e) = cur.take() {
            e.see = see.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            out.push(e);
        }
        see.clear();
    };
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.starts_with("<!--") { continue; }
        if let Some(h) = line.strip_prefix("## ") {
            flush(&mut cur, &mut see_raw, &mut out);
            let mut it = h.split_whitespace();
            let id = it.next().unwrap_or("").to_string();
            let key = it.next().unwrap_or("").to_string();
            cur = Some(Explanation { id, key, ..Default::default() });
            field = None;
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        if let Some((name, rest)) = line.split_once(':') {
            if let Some(f) = FIELDS.iter().find(|f| **f == name) {
                field = Some(f);
                match *f {
                    "title" => e.title = rest.trim().into(),
                    "what" => e.what = rest.trim().into(),
                    "why" => e.why = rest.trim().into(),
                    "fix" => e.fix = rest.trim().into(),
                    "example" => e.example = rest.trim().into(),
                    "see" => see_raw = rest.trim().into(),
                    _ => e.hint = rest.trim().into(),
                }
                continue;
            }
        }
        let Some(f) = field else { continue };
        let t = line.trim();
        if f == "example" {
            let body = line.strip_prefix("  ").unwrap_or(line);
            e.example.push('\n');
            e.example.push_str(body);
            continue;
        }
        if t.is_empty() { continue; }
        let target: &mut String = match f { "title" => &mut e.title, "what" => &mut e.what, "why" => &mut e.why, "fix" => &mut e.fix, "see" => &mut see_raw, _ => &mut e.hint };
        if !target.is_empty() { target.push(' '); }
        target.push_str(t);
    }
    flush(&mut cur, &mut see_raw, &mut out);
    out
}

/// All entries, parsed once.
pub fn all() -> &'static [Explanation] {
    static T: OnceLock<Vec<Explanation>> = OnceLock::new();
    T.get_or_init(|| parse(TEXT))
}

/// Entries for a query: `ID/key` (one entry), an id such as `ICV-002` (every key of that id), or a key such as `timing-control`.
pub fn explain_all(q: &str) -> Vec<&'static Explanation> {
    let q = q.trim();
    if q.is_empty() { return vec![]; }
    if let Some((id, key)) = q.split_once('/') {
        return all().iter().filter(|e| e.id.eq_ignore_ascii_case(id.trim()) && e.key.eq_ignore_ascii_case(key.trim())).collect();
    }
    let by_id: Vec<&Explanation> = all().iter().filter(|e| e.id.eq_ignore_ascii_case(q)).collect();
    if !by_id.is_empty() { return by_id; }
    all().iter().filter(|e| e.key.eq_ignore_ascii_case(q)).collect()
}

/// The first entry for a query (see `explain_all`).
pub fn explain(q: &str) -> Option<&'static Explanation> { explain_all(q).into_iter().next() }

/// The entry for a message: exact `id` and `key` first, else the first entry of the id.
pub fn explain_msg(m: &Msg) -> Option<&'static Explanation> {
    all().iter().find(|e| e.id == m.id && e.key == m.key).or_else(|| all().iter().find(|e| e.id == m.id))
}

/// The one-line hint of a message, if its entry has one.
pub fn hint_of(m: &Msg) -> Option<&'static str> { explain_msg(m).map(|e| e.hint.as_str()).filter(|h| !h.is_empty()) }

/// An entry as plain text for the command line (and for copying).
pub fn render(e: &Explanation) -> String {
    let mut s = format!("{} {}: {}\n\nWhat it means\n  {}\n\nWhy it happens\n  {}\n\nHow to fix it\n  {}\n", e.id, e.key, e.title, e.what, e.why, e.fix);
    if !e.example.is_empty() { s.push_str("\nExample\n"); for l in e.example.lines() { s.push_str("  "); s.push_str(l); s.push('\n'); } }
    if !e.see.is_empty() { s.push_str(&format!("\nSee also: {}\n", e.see.join(", "))); }
    s
}

/// `similera-cli explain <ID|key|ID/key>` prints the entry (every key of an id); `explain --list` prints one line per entry.
/// Exit codes: 0 found, 1 no entry for the query, 2 usage.
pub fn cli(a: &[String]) -> i32 {
    match a.first().map(|s| s.as_str()) {
        Some("--list") => { for e in all() { println!("{:<8} {:<18} {}", e.id, e.key, e.title); } 0 }
        Some(q) if !q.starts_with("--") => {
            let v = explain_all(q);
            if v.is_empty() { eprintln!("no explanation for `{q}`; `similera-cli explain --list` shows the ids that have one"); return 1; }
            for (i, e) in v.iter().enumerate() { if i > 0 { println!("\n----------------------------------------\n"); } print!("{}", render(e)); }
            0
        }
        _ => { eprintln!("usage: similera-cli explain <ID | ID/key | key>\n       similera-cli explain --list"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{known_keys, parse_log, Sev};
    use std::collections::BTreeSet;

    fn declared() -> BTreeSet<(String, String)> {
        let mut s: BTreeSet<(String, String)> = known_keys().into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        s.extend(crate::pack::PCK_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(OTHER_KEYS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::lint::LNT_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::rundiff::RUN_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::clockcfg::CLK_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::timingcons::TIM_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::datapack::DAT_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::breadboard::checks::BB_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s.extend(crate::simsch::SCH_ROWS.iter().map(|r| (r.0.to_string(), r.1.to_string())));
        s
    }

    #[test]
    fn parser_reads_fields_and_continuations() {
        let t = "<!-- c -->\n## AAA-001 some-key\ntitle: T\nwhat: one\n  two\nwhy: w\nfix: f\nexample: x = 1;\n    y = 2;\n  z = 3;\nsee: AAA-002, BBB-003\nhint: h\n\n## AAA-002 other\ntitle: U\n";
        let v = parse(t);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].key.as_str()), ("AAA-001", "some-key"));
        assert_eq!(v[0].what, "one two");
        assert_eq!(v[0].example, "x = 1;\n  y = 2;\nz = 3;");
        assert_eq!(v[0].see, vec!["AAA-002", "BBB-003"]);
        assert_eq!(v[0].hint, "h");
        assert_eq!(v[1].title, "U");
    }

    /// Every id/key the program can raise has an entry, and every entry belongs to an id/key the program can raise.
    #[test]
    fn explanations_and_raised_keys_match_exactly() {
        let d = declared();
        let e: BTreeSet<(String, String)> = all().iter().map(|x| (x.id.clone(), x.key.clone())).collect();
        let missing: Vec<_> = d.difference(&e).collect();
        let extra: Vec<_> = e.difference(&d).collect();
        assert!(missing.is_empty(), "no explanation for: {missing:?}");
        assert!(extra.is_empty(), "explanation without a raised id/key: {extra:?}");
        assert_eq!(all().len(), e.len(), "duplicate id/key in explanations.md");
    }

    /// Drift guard: an id written as a string literal in any source file (a new message added without an explanation) fails here.
    #[test]
    fn every_id_literal_in_the_sources_has_an_entry() {
        let sources = [
            include_str!("board.rs"), include_str!("hw.rs"), include_str!("exec.rs"), include_str!("flow.rs"), include_str!("report.rs"),
            include_str!("pack.rs"), include_str!("cli.rs"), include_str!("messages.rs"), include_str!("runlog.rs"), include_str!("project.rs"),
            include_str!("templates.rs"), include_str!("simnet.rs"), include_str!("lint.rs"), include_str!("newproject.rs"), include_str!("doctor.rs"),
            include_str!("rundiff.rs"), include_str!("clockcfg.rs"), include_str!("datapack.rs"), include_str!("d2xx_backend.rs"), include_str!("../../loader/src/transport.rs"),
            include_str!("simsch.rs"), include_str!("breadboard.rs"), include_str!("breadboard/checks.rs"),
        ];
        // ids used only to test the "unknown id" paths
        let not_real = ["HW-099"];
        let have: BTreeSet<&str> = all().iter().map(|e| e.id.as_str()).collect();
        let mut missing = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for s in sources {
            let b = s.as_bytes();
            for i in 0..b.len().saturating_sub(8) {
                if b[i] == b'"' && b[i + 1..i + 4].iter().all(|c| c.is_ascii_uppercase()) && b[i + 4] == b'-' && b[i + 5..i + 8].iter().all(|c| c.is_ascii_digit()) && b[i + 8] == b'"' {
                    let id = &s[i + 1..i + 8];
                    seen.insert(id.to_string());
                    if !have.contains(id) && !not_real.contains(&id) { missing.insert(id.to_string()); }
                }
            }
        }
        // the scanner must find the ids at all (a silent no-match would make this test vacuous)
        assert!(seen.len() >= 40, "scanner found only {} id literals", seen.len());
        assert!(missing.is_empty(), "ids in the sources without an entry in explanations.md: {missing:?}");
    }

    #[test]
    fn entries_are_complete_and_cross_references_resolve() {
        let ids: BTreeSet<&str> = all().iter().map(|e| e.id.as_str()).collect();
        for e in all() {
            let n = format!("{} {}", e.id, e.key);
            assert!(!e.title.is_empty() && !e.what.is_empty() && !e.fix.is_empty(), "{n}: title, what and fix are required");
            assert!(!e.why.is_empty(), "{n}: why is required");
            for s in &e.see { assert!(ids.contains(s.as_str()), "{n}: `see` names an id without an entry: {s}"); }
            assert!(e.hint.len() <= 200, "{n}: hint is a single short line");
        }
    }

    #[test]
    fn lookup_forms() {
        assert_eq!(explain("YOS-007").unwrap().key, "timing-control");
        assert_eq!(explain("yos-007/TIMING-CONTROL").unwrap().id, "YOS-007");
        assert_eq!(explain("timing-control").unwrap().id, "YOS-007");
        assert_eq!(explain_all("ICV-002").len(), 2);
        assert!(explain("ZZZ-999").is_none());
        assert!(explain("").is_none());
        assert!(explain("YOS-007/nope").is_none());
    }

    /// GS-3: the delay explanation says why a delay passes simulation and fails synthesis, and a hint is attached to the message.
    #[test]
    fn yos_007_explains_delays_and_has_a_hint() {
        let m = parse_log("yosys", include_str!("../tests/fixtures/logs/p4_delay.txt"));
        let d: Vec<_> = m.iter().filter(|x| x.id == "YOS-007").collect();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].sev, Sev::Error);
        let e = explain_msg(d[0]).unwrap();
        for w in ["simulation", "clock", "testbench", "counter"] { assert!(e.fix.to_lowercase().contains(w) || e.why.to_lowercase().contains(w) || e.what.to_lowercase().contains(w), "missing `{w}`"); }
        assert!(hint_of(d[0]).unwrap().contains("simulation"));
        // the generic error that follows is a different message and gets its own entry, not the delay text
        let generic = m.iter().find(|x| x.id == "YOS-001").unwrap();
        assert_ne!(explain_msg(generic).unwrap().key, "timing-control");
    }

    #[test]
    fn unknown_id_is_graceful() {
        let m = Msg::generic(Sev::Error, "yosys", "something odd".into(), "t", None, None);
        assert_eq!(explain_msg(&m).unwrap().id, "GEN-001");
        let u = Msg { id: "ZZZ-999".into(), key: "x".into(), ..m.clone() };
        assert!(explain_msg(&u).is_none() && hint_of(&u).is_none());
    }

    #[test]
    fn render_has_all_parts() {
        let s = render(explain("YOS-007").unwrap());
        for p in ["What it means", "Why it happens", "How to fix it", "Example", "See also: YOS-001"] { assert!(s.contains(p), "{p}"); }
    }
}

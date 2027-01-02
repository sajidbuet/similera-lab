// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// "Explain this step" (spec 43, GS-12): a short own-words text for each flow stage (Simulate, Waveform simulation, Lint, Synthesize,
// Implement, Generate bitstream, Program device): what the step does, which tool does it, which files it reads and writes and how long it
// typically takes. The texts are in `steps.md` (embedded); the Flow Navigator and the Build Log header show them in a popover.
use crate::flow::Step;
use std::sync::OnceLock;

const TEXT: &str = include_str!("../steps.md");

/// The keys of the entries, in flow order.
pub const KEYS: [&str; 7] = ["simulate", "waveform", "lint", "synthesize", "implement", "bitstream", "program"];

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StepInfo {
    pub key: String,
    pub title: String,
    pub what: String,
    pub tools: String,
    pub reads: String,
    pub writes: String,
    pub time: String,
    pub tip: String,
}

const FIELDS: [&str; 7] = ["title", "what", "tools", "reads", "writes", "time", "tip"];

/// Parses the text of `steps.md` (`## key` starts an entry; a field starts at column 0 with `name:` and continues on the lines that follow).
pub fn parse(text: &str) -> Vec<StepInfo> {
    let mut out: Vec<StepInfo> = vec![];
    let mut cur: Option<StepInfo> = None;
    let mut field: Option<&'static str> = None;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.starts_with("<!--") { continue; }
        if let Some(h) = line.strip_prefix("## ") {
            if let Some(e) = cur.take() { out.push(e); }
            cur = Some(StepInfo { key: h.trim().to_string(), ..Default::default() });
            field = None;
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        if let Some((name, rest)) = line.split_once(':') {
            if let Some(f) = FIELDS.iter().find(|f| **f == name) {
                field = Some(f);
                set(e, f, rest.trim(), false);
                continue;
            }
        }
        if let Some(f) = field { let t = line.trim(); if !t.is_empty() { set(e, f, t, true); } }
    }
    if let Some(e) = cur.take() { out.push(e); }
    out
}

fn set(e: &mut StepInfo, f: &str, v: &str, append: bool) {
    let t: &mut String = match f { "title" => &mut e.title, "what" => &mut e.what, "tools" => &mut e.tools, "reads" => &mut e.reads, "writes" => &mut e.writes, "time" => &mut e.time, _ => &mut e.tip };
    if append { if !t.is_empty() { t.push(' '); } t.push_str(v); } else { *t = v.to_string(); }
}

pub fn all() -> &'static [StepInfo] {
    static T: OnceLock<Vec<StepInfo>> = OnceLock::new();
    T.get_or_init(|| parse(TEXT))
}

pub fn info(key: &str) -> Option<&'static StepInfo> { all().iter().find(|e| e.key == key) }

/// The entry key of a flow step.
pub fn key_of(s: Step) -> &'static str {
    match s { Step::Sim => "simulate", Step::Vwf => "waveform", Step::Synth => "synthesize", Step::Impl => "implement", Step::Bit => "bitstream" }
}

/// The entry for a step of a stored run: `target` is the run's target text (run.json), `tool` the tool of the step. `None` for steps that have
/// no entry (the post-synthesis simulation, whose Yosys step is not the synthesis step).
pub fn key_of_run(target: &str, tool: &str) -> Option<&'static str> {
    let t = target.to_ascii_lowercase();
    if t == "lint" { return Some("lint"); }
    if t == "program" || t == "detect" { return Some("program"); }
    if t.contains("post-synthesis") { return None; }
    match tool.to_ascii_lowercase().as_str() {
        "iverilog" | "vvp" => Some(if t.contains("waveform") { "waveform" } else { "simulate" }),
        "yosys" => Some("synthesize"),
        "nextpnr-himbaechel" | "nextpnr" => Some("implement"),
        "fpga-as" | "gowin_pack" => Some("bitstream"),
        "openfpgaloader" | "ofl" => Some("program"),
        _ => None,
    }
}

/// Plain text of an entry (for the popover's Copy button and the command line).
pub fn render(e: &StepInfo) -> String {
    format!("{}\n\nWhat it does\n  {}\n\nTool\n  {}\n\nReads\n  {}\n\nWrites\n  {}\n\nTypical time\n  {}\n\nTip\n  {}\n", e.title, e.what, e.tools, e.reads, e.writes, e.time, e.tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_of_the_flow_has_a_complete_text() {
        for s in [Step::Sim, Step::Vwf, Step::Synth, Step::Impl, Step::Bit] {
            let e = info(key_of(s)).unwrap_or_else(|| panic!("no text for {s:?}"));
            assert_eq!(e.title, s.title(), "the entry's title is the step's menu name");
        }
        for k in KEYS {
            let e = info(k).unwrap_or_else(|| panic!("no entry {k}"));
            for (n, v) in [("title", &e.title), ("what", &e.what), ("tools", &e.tools), ("reads", &e.reads), ("writes", &e.writes), ("time", &e.time), ("tip", &e.tip)] {
                assert!(!v.is_empty(), "{k}: field {n} is empty");
            }
        }
        assert_eq!(all().len(), KEYS.len(), "an entry without a key in KEYS, or a key without an entry");
        assert_eq!(info("program").unwrap().title, "Program Device");
        assert_eq!(info("lint").unwrap().title, "Check Design (Lint)");
    }

    #[test]
    fn run_steps_map_to_entries() {
        assert_eq!(key_of_run("Run Implementation", "yosys"), Some("synthesize"));
        assert_eq!(key_of_run("Run Implementation", "nextpnr-himbaechel"), Some("implement"));
        assert_eq!(key_of_run("Run Simulation", "vvp"), Some("simulate"));
        assert_eq!(key_of_run("Waveform Simulation", "iverilog"), Some("waveform"));
        assert_eq!(key_of_run("Lint", "yosys"), Some("lint"));
        assert_eq!(key_of_run("program", "openFPGALoader"), Some("program"));
        assert_eq!(key_of_run("Post-synthesis functional simulation", "yosys"), None);
        assert_eq!(key_of_run("x", "mystery"), None);
    }
}

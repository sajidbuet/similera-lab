// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Command record (spec 4.5, 9.5): one JSON object per tool run, one line each, in runs/<id>/commands.jsonl.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CmdRecord {
    pub format: u32,
    /// local time `YYYY-MM-DDTHH:MM:SS`
    pub t: String,
    pub tool: String,
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: String,
    /// exit code; `null` when the tool did not start or was stopped
    pub rc: Option<i32>,
    pub secs: f32,
    /// `minimal`: SystemRoot, windir, TEMP, TMP and a PATH of the two Windows folders (the environment `flow::run_cmd` gives the tool)
    pub env: String,
}

impl CmdRecord {
    pub fn to_line(&self) -> String { serde_json::to_string(self).unwrap_or_default() }
}

/// Command line as one string that works in a new terminal (arguments with spaces are quoted).
pub fn command_line(exe: &str, args: &[String]) -> String {
    let q = |s: &str| if s.contains(' ') || s.is_empty() { format!("\"{s}\"") } else { s.to_string() };
    let mut v = vec![q(exe)];
    v.extend(args.iter().map(|a| q(a)));
    v.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn record_roundtrip() {
        let r = CmdRecord { format: 1, t: "2026-12-03T10:15:02".into(), tool: "yosys".into(), exe: "yosys.exe".into(), args: vec!["-l".into(), "a b.log".into()], cwd: "C:/p".into(), rc: Some(0), secs: 6.1, env: "minimal".into() };
        let back: CmdRecord = serde_json::from_str(&r.to_line()).unwrap();
        assert_eq!(back, r);
        assert!(!r.to_line().contains('\n'));
    }
    #[test]
    fn quoting() { assert_eq!(command_line("a.exe", &["x y".into(), "z".into()]), "a.exe \"x y\" z"); }
}

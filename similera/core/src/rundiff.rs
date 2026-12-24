// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Run history and log diff (spec 43, GS-11): the list of run folders with status, size and Keep flag; a line diff of the step logs of two
// runs after masking what changes from run to run (time stamps, run ids, durations, temporary paths, Yosys' log hash and CPU line);
// Keep and delete with their rules; `similera-cli runs list|diff|keep|rm`. No regex and no diff crate: the matcher below is an own
// Myers diff with a stated size cap.
//
// Caps (measured against the largest log of this project, Hazard3's Yosys log with 14,319 lines):
//   MAX_LINES  300,000 lines per side and step; above it the step is skipped with RUN-001 (never a silent truncation).
//   MAX_EDIT   2,000 edited lines in the part that differs (after the equal beginning and end are cut off); above it the difference is shown
//              as "all removed, all added" and the step is marked `coarse` (exact up to the cap, honest above it).
use crate::fsx::PathExt as _;
use crate::messages::Sev;
use crate::runlog::{self, LogReader};
use std::path::{Path, PathBuf};

/// Messages of this module: the same rows must be in spec 9.4; the explanations are in `explanations.md`.
pub const RUN_ROWS: &[(&str, &str, Sev, &str)] = &[
    ("RUN-001", "diff-too-large", Sev::Warning, "a step log is too large to compare line by line: this step was skipped"),
    ("RUN-002", "run-not-found", Sev::Error, "no run with this id in the project's runs folder"),
    ("RUN-003", "keep-protected", Sev::Warning, "a run marked Keep is not deleted: remove the mark first"),
];

pub const MAX_LINES: usize = 300_000;
pub const MAX_EDIT: usize = 2_000;
/// Same lines shown around a change.
pub const CONTEXT: usize = 2;

// ---- the list of runs ---------------------------------------------------------------------------------------------------------------

/// One row of the run history.
#[derive(Clone, Debug, PartialEq)]
pub struct RunInfo {
    pub id: String,
    pub dir: PathBuf,
    pub status: String,
    pub target: String,
    pub top: String,
    pub started: String,
    pub secs: f32,
    /// return code of the failed step, else of the last step (None while nothing finished)
    pub rc: Option<i32>,
    pub keep: bool,
    pub verbosity: String,
    /// id of the device pack the run used ("" when none)
    pub pack: String,
    pub steps: usize,
}

/// The runs of `<project>/runs/`, newest first (the id is the start time, so sorting the id sorts by time).
pub fn run_infos(project_dir: &Path) -> Vec<RunInfo> {
    let mut v: Vec<RunInfo> = runlog::list_runs(project_dir).into_iter().map(|r| {
        let j: Option<serde_json::Value> = crate::fsx::read_to_string(r.dir.join("run.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let failed = j.as_ref().and_then(|v| v["failed_step"].as_u64()).map(|n| n as u32);
        let rc = match failed {
            Some(n) => r.steps.iter().find(|s| s.n == n).and_then(|s| s.rc),
            None => r.steps.iter().rev().find_map(|s| s.rc),
        };
        let pack = j.as_ref().and_then(|v| v["pack"]["id"].as_str()).unwrap_or("").to_string();
        RunInfo { keep: runlog::is_keep(&r.dir), id: r.id, status: r.status, target: r.target, top: r.top, started: r.started, secs: r.secs, rc, verbosity: r.verbosity, pack, steps: r.steps.len(), dir: r.dir }
    }).collect();
    v.sort_by(|a, b| b.id.cmp(&a.id));
    v
}

/// Total size of the files below a folder, in bytes.
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = crate::fsx::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() { stack.push(e.path()); } else { total += m.len(); }
        }
    }
    total
}

/// `1.5 MB` style size.
pub fn fmt_size(b: u64) -> String {
    if b >= 1 << 20 { format!("{:.1} MB", b as f64 / (1u64 << 20) as f64) } else if b >= 1 << 10 { format!("{:.0} kB", b as f64 / 1024.0) } else { format!("{b} B") }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunError { NotFound(String), Keep(String), Io(String) }

impl RunError {
    /// `(id, text)` for the Messages panel and the command line.
    pub fn id_text(&self) -> (&'static str, String) {
        match self {
            RunError::NotFound(id) => ("RUN-002", format!("no run `{id}` in the runs folder")),
            RunError::Keep(id) => ("RUN-003", format!("run `{id}` is marked Keep and was not deleted")),
            RunError::Io(e) => ("RUN-002", e.clone()),
        }
    }
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { let (id, t) = self.id_text(); write!(f, "{id}: {t}") }
}

/// The Messages-panel message for an id of `RUN_ROWS` (`t` is the time stamp text).
pub fn run_msg(id: &str, text: String, t: &str) -> crate::messages::Msg {
    let (key, sev) = RUN_ROWS.iter().find(|r| r.0 == id).map_or(("", Sev::Error), |r| (r.1, r.2));
    crate::messages::Msg { id: id.into(), key: key.into(), sev, tool: "runs".into(), text, t: t.into(), loc: None, col: None, log_ref: None }
}

/// The run folder `<project>/runs/<id>`, only if `id` is a plain folder name (letters, digits, `-`, `_`) of an existing folder: a hand-typed
/// `..` or a path never leaves `runs/`.
pub fn resolve(project_dir: &Path, id: &str) -> Result<PathBuf, RunError> {
    let ok = !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let p = project_dir.join("runs").join(id);
    if ok && p.fs_is_dir() { Ok(p) } else { Err(RunError::NotFound(id.to_string())) }
}

pub fn set_keep(project_dir: &Path, id: &str, keep: bool) -> Result<(), RunError> {
    let d = resolve(project_dir, id)?;
    runlog::set_keep(&d, keep).map_err(|e| RunError::Io(e.to_string()))
}

/// Deletes a run folder. A run marked Keep is refused (RUN-003); nothing outside `runs/` is touched.
pub fn delete_run(project_dir: &Path, id: &str) -> Result<(), RunError> {
    let d = resolve(project_dir, id)?;
    if runlog::is_keep(&d) { return Err(RunError::Keep(id.to_string())); }
    crate::fsx::remove_dir_all(&d).map_err(|e| RunError::Io(e.to_string()))
}

/// The retention setting of a project: the key `runs_keep` of `similera.proj` (1 to 1000), 20 when absent or invalid.
pub fn keep_setting(p: &crate::project::Project) -> usize {
    p.get("runs_keep").and_then(|s| s.trim().parse::<usize>().ok()).filter(|n| (1..=1000).contains(n)).unwrap_or(20)
}

// ---- masking ------------------------------------------------------------------------------------------------------------------------

fn is_num(w: &str) -> bool {
    let t = w.strip_prefix('+').unwrap_or(w);
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.chars().any(|c| c.is_ascii_digit()) && t.matches('.').count() <= 1
}

/// `0.39s`, `+1.234s`, `12ms`, `3sec`: a number with a time unit directly after it (`ns` and `MHz` are not times of a run).
fn is_dur_word(core: &str) -> bool {
    ["ms", "sec", "secs", "s"].iter().any(|u| core.strip_suffix(u).map_or(false, is_num))
}

/// Replaces every match of a digit pattern (`d` = one digit, other characters literal) that has no digit directly before or after it.
fn replace_pat(s: &str, pat: &str, with: &str) -> String {
    let p: Vec<u8> = pat.bytes().collect();
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut last = 0;
    while i + p.len() <= b.len() {
        let hit = p.iter().enumerate().all(|(k, &pc)| if pc == b'd' { b[i + k].is_ascii_digit() } else { b[i + k] == pc })
            && (i == 0 || !b[i - 1].is_ascii_digit()) && (i + p.len() == b.len() || !b[i + p.len()].is_ascii_digit());
        if hit { out.push_str(&s[last..i]); out.push_str(with); i += p.len(); last = i; } else { i += 1; }
    }
    out.push_str(&s[last..]);
    out
}

/// Run ids `20261204-101502` and `20261204-101502-2` (the date and time at the start of the run, and the suffix when two runs started in one second).
fn replace_run_ids(s: &str) -> String {
    let pat = b"dddddddd-dddddd";
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let (mut i, mut last) = (0, 0);
    while i + pat.len() <= b.len() {
        let hit = pat.iter().enumerate().all(|(k, &pc)| if pc == b'd' { b[i + k].is_ascii_digit() } else { b[i + k] == pc }) && (i == 0 || !b[i - 1].is_ascii_digit());
        let mut end = i + pat.len();
        if hit && end < b.len() && b[end] == b'-' {
            let mut j = end + 1;
            while j < b.len() && b[j].is_ascii_digit() && j < end + 4 { j += 1; }
            if j > end + 1 && (j == b.len() || !b[j].is_ascii_alphanumeric()) { end = j; }
        }
        if hit && (end == b.len() || !b[end].is_ascii_digit()) { out.push_str(&s[last..i]); out.push_str("<RUN>"); i = end; last = end; } else { i += 1; }
    }
    out.push_str(&s[last..]);
    out
}

fn looks_temp_path(core: &str) -> bool {
    let l = core.to_lowercase().replace('\\', "/");
    let abs = l.starts_with('/') || (l.len() > 2 && l.as_bytes()[1] == b':' && l.as_bytes()[2] == b'/');
    abs && (l.contains("/temp/") || l.ends_with("/temp") || l.contains("/tmp/") || l.ends_with("/tmp") || l.contains("runs/<run>"))
}

/// Yosys with `-t` (the Verbose and Debug levels) starts every line with the seconds since the start, `[00000.000049] `: dropped, so a Normal
/// run and a Verbose run of the same project compare line for line.
fn strip_elapsed(line: &str) -> &str {
    let b = line.as_bytes();
    if b.len() >= 14 && b[0] == b'[' && b[6] == b'.' && b[13] == b']' && b[1..6].iter().all(u8::is_ascii_digit) && b[7..13].iter().all(u8::is_ascii_digit) {
        return if b.get(14) == Some(&b' ') { &line[15..] } else { &line[14..] };
    }
    line
}

/// The text of a log line with what changes from run to run replaced by a tag: `<RUN>` (run ids), `<DATE>`, `<TIME>`, `<DUR>` (a number with
/// s, sec or ms), `<TMP>` (an absolute path in a temporary folder or in a run folder), and the tail of Yosys' `Logfile hash:` and
/// `CPU: user` lines. Two runs of the same project then show only the lines that really differ.
pub fn mask(line: &str) -> String {
    let line = strip_elapsed(line);
    if let Some(i) = line.find("Logfile hash:") { return format!("{}Logfile hash: <HASH>", &line[..i]); }
    if let Some(i) = line.find("CPU: user") { return format!("{}CPU: <CPU>", &line[..i]); }
    let words: Vec<&str> = line.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for (i, w) in words.iter().enumerate() {
        let lead_end = w.find(|c: char| !"([{\"'".contains(c)).unwrap_or(w.len());
        let (lead, rest) = w.split_at(lead_end);
        let trail_start = rest.rfind(|c: char| !")]},;:.\"'".contains(c)).map_or(0, |p| p + rest[p..].chars().next().map_or(1, |c| c.len_utf8()));
        let (core, trail) = rest.split_at(trail_start);
        let mut core = replace_run_ids(core);
        if looks_temp_path(&core) { core = "<TMP>".into(); }
        else {
            core = replace_pat(&core, "dddd-dd-dd", "<DATE>");
            core = replace_pat(&core, "dd:dd:dd", "<TIME>");
            let next_unit = words.get(i + 1).map_or(false, |n| matches!(n.trim_end_matches([')', ',', ';', '.']), "s" | "sec" | "secs" | "seconds" | "ms"));
            if is_dur_word(&core) || (is_num(&core) && next_unit) { core = "<DUR>".into(); }
        }
        out.push(format!("{lead}{core}{trail}"));
    }
    out.join(" ")
}

// ---- the diff -----------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Same, Add, Del }

/// One edit operation: `Same(i, j)` line i of A equals line j of B, `Del(i)` line i of A is gone, `Add(j)` line j of B is new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op { Same(usize, usize), Del(usize), Add(usize) }

/// Myers' O(ND) difference of two line lists, exact up to `max_d` edited lines (`None` above it).
fn myers<T: PartialEq>(a: &[T], b: &[T], max_d: usize) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let maxd = ((n + m) as usize).min(max_d) as isize;
    let off = maxd + 1;
    let mut v = vec![0isize; (2 * off + 3) as usize];
    // trace[d] holds v[-d..=d] as it was before round d
    let mut trace: Vec<Vec<i32>> = Vec::new();
    let mut found: Option<isize> = None;
    'outer: for d in 0..=maxd {
        trace.push(((off - d)..=(off + d)).map(|i| v[i as usize] as i32).collect());
        let mut k = -d;
        while k <= d {
            let ik = (off + k) as usize;
            let mut x = if k == -d || (k != d && v[ik - 1] < v[ik + 1]) { v[ik + 1] } else { v[ik - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] { x += 1; y += 1; }
            v[ik] = x;
            if x >= n && y >= m { found = Some(d); break 'outer; }
            k += 2;
        }
    }
    let dmax = found?;
    let mut ops: Vec<Op> = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=dmax).rev() {
        if d == 0 {
            while x > 0 && y > 0 { ops.push(Op::Same((x - 1) as usize, (y - 1) as usize)); x -= 1; y -= 1; }
            break;
        }
        let vd = &trace[d as usize];
        let at = |k: isize| vd[(k + d) as usize] as isize;
        let k = x - y;
        let prev_k = if k == -d || (k != d && at(k - 1) < at(k + 1)) { k + 1 } else { k - 1 };
        let prev_x = at(prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y { ops.push(Op::Same((x - 1) as usize, (y - 1) as usize)); x -= 1; y -= 1; }
        if x == prev_x { ops.push(Op::Add((y - 1) as usize)); y -= 1; } else { ops.push(Op::Del((x - 1) as usize)); x -= 1; }
    }
    ops.reverse();
    Some(ops)
}

/// The edit operations that turn `a` into `b`; `.1` is true when the part that differs was too big for an exact diff and is shown as
/// "all removed, all added".
pub fn diff_lines(a: &[String], b: &[String]) -> (Vec<Op>, bool) {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] { pre += 1; }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] { suf += 1; }
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut ops: Vec<Op> = (0..pre).map(|i| Op::Same(i, i)).collect();
    let mut coarse = false;
    if am.is_empty() { ops.extend((0..bm.len()).map(|j| Op::Add(pre + j))); }
    else if bm.is_empty() { ops.extend((0..am.len()).map(|i| Op::Del(pre + i))); }
    else {
        match myers(am, bm, MAX_EDIT) {
            Some(mid) => ops.extend(mid.into_iter().map(|o| match o { Op::Same(i, j) => Op::Same(pre + i, pre + j), Op::Del(i) => Op::Del(pre + i), Op::Add(j) => Op::Add(pre + j) })),
            None => { coarse = true; ops.extend((0..am.len()).map(|i| Op::Del(pre + i))); ops.extend((0..bm.len()).map(|j| Op::Add(pre + j))); }
        }
    }
    for k in 0..suf { ops.push(Op::Same(a.len() - suf + k, b.len() - suf + k)); }
    (ops, coarse)
}

/// One displayed line of a step diff: a change, or a same line next to one (context).
#[derive(Clone, Debug, PartialEq)]
pub struct DiffLine {
    pub kind: Kind,
    /// 0-based line numbers in the log of run A and of run B (`a` for a removed or same line, `b` for an added or same line)
    pub a: Option<u32>,
    pub b: Option<u32>,
    /// the text as stored (not masked)
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StepDiff {
    pub tool: String,
    /// step numbers in run A and run B (None: the step exists in the other run only)
    pub n_a: Option<u32>,
    pub n_b: Option<u32>,
    pub lines_a: usize,
    pub lines_b: usize,
    pub added: usize,
    pub removed: usize,
    /// changes with up to `CONTEXT` same lines on each side; runs of same lines further away are not listed
    pub lines: Vec<DiffLine>,
    /// the part that differs was too big for an exact diff (see `MAX_EDIT`)
    pub coarse: bool,
    /// why the step was not compared (RUN-001 text), if it was not
    pub skipped: Option<String>,
}

impl StepDiff {
    pub fn changed(&self) -> bool { self.added + self.removed > 0 || self.skipped.is_some() || self.n_a.is_none() || self.n_b.is_none() }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunDiff { pub a: String, pub b: String, pub steps: Vec<StepDiff> }

impl RunDiff {
    /// No step differs (after masking), no step is missing in one of the runs, none was skipped.
    pub fn identical(&self) -> bool { self.steps.iter().all(|s| !s.changed()) }
    pub fn added(&self) -> usize { self.steps.iter().map(|s| s.added).sum() }
    pub fn removed(&self) -> usize { self.steps.iter().map(|s| s.removed).sum() }
}

/// The lines of a stored step log (display text: no terminator, no escape sequences), read with its index so no line is split wrongly.
pub fn read_lines(log: &Path) -> std::io::Result<Vec<String>> {
    let rd = LogReader::open(log)?;
    let data = crate::fsx::read(log)?;
    Ok(rd.entries.iter().map(|e| {
        let (s, t) = (e.offset as usize, (e.offset + e.len as u64) as usize);
        runlog::display(data.get(s..t.min(data.len())).unwrap_or(&[]))
    }).collect())
}

/// Diff of two lists of lines already read (masking is applied here).
pub fn diff_text(tool: &str, a: &[String], b: &[String]) -> StepDiff {
    let mut sd = StepDiff { tool: tool.to_string(), lines_a: a.len(), lines_b: b.len(), ..Default::default() };
    if a.len() > MAX_LINES || b.len() > MAX_LINES {
        sd.skipped = Some(format!("{} lines in run A and {} in run B: over the limit of {MAX_LINES} lines per step (RUN-001)", a.len(), b.len()));
        return sd;
    }
    let (ma, mb): (Vec<String>, Vec<String>) = (a.iter().map(|l| mask(l)).collect(), b.iter().map(|l| mask(l)).collect());
    let (ops, coarse) = diff_lines(&ma, &mb);
    sd.coarse = coarse;
    sd.added = ops.iter().filter(|o| matches!(o, Op::Add(_))).count();
    sd.removed = ops.iter().filter(|o| matches!(o, Op::Del(_))).count();
    // keep the changes and CONTEXT same lines around them
    let changed: Vec<bool> = ops.iter().map(|o| !matches!(o, Op::Same(..))).collect();
    let mut near = vec![false; ops.len()];
    for (i, c) in changed.iter().enumerate() {
        if *c { for j in i.saturating_sub(CONTEXT)..=(i + CONTEXT).min(ops.len().saturating_sub(1)) { near[j] = true; } }
    }
    for (i, o) in ops.iter().enumerate() {
        if !near[i] { continue; }
        sd.lines.push(match *o {
            Op::Same(x, y) => DiffLine { kind: Kind::Same, a: Some(x as u32), b: Some(y as u32), text: b[y].clone() },
            Op::Del(x) => DiffLine { kind: Kind::Del, a: Some(x as u32), b: None, text: a[x].clone() },
            Op::Add(y) => DiffLine { kind: Kind::Add, a: None, b: Some(y as u32), text: b[y].clone() },
        });
    }
    sd
}

/// Diff of the step logs of two runs. Steps are paired by tool and by the order of that tool's steps in the run (the second `yosys` step of A with the
/// second of B); a step that has no partner is listed with its line count and marked as missing on one side.
pub fn diff_runs(project_dir: &Path, id_a: &str, id_b: &str) -> Result<RunDiff, RunError> {
    let (da, db) = (resolve(project_dir, id_a)?, resolve(project_dir, id_b)?);
    let runs = runlog::list_runs(project_dir);
    let find = |id: &str| runs.iter().find(|r| r.id == id).cloned().ok_or_else(|| RunError::NotFound(id.to_string()));
    let (ra, rb) = (find(id_a)?, find(id_b)?);
    let key = |steps: &[runlog::StepSummary]| -> Vec<(String, usize, u32, String)> {
        let mut seen: std::collections::HashMap<String, usize> = Default::default();
        steps.iter().map(|s| { let k = seen.entry(s.tool.clone()).or_insert(0); *k += 1; (s.tool.clone(), *k, s.n, s.log.clone()) }).collect()
    };
    let (ka, kb) = (key(&ra.steps), key(&rb.steps));
    let mut out = RunDiff { a: id_a.to_string(), b: id_b.to_string(), steps: vec![] };
    for (tool, ord, na, la) in &ka {
        match kb.iter().find(|(t, o, _, _)| t == tool && o == ord) {
            Some((_, _, nb, lb)) => {
                let (xa, xb) = (read_lines(&da.join(la)), read_lines(&db.join(lb)));
                let mut sd = match (xa, xb) {
                    (Ok(x), Ok(y)) => diff_text(tool, &x, &y),
                    (Err(e), _) | (_, Err(e)) => StepDiff { tool: tool.clone(), skipped: Some(format!("a log could not be read: {e}")), ..Default::default() },
                };
                sd.n_a = Some(*na); sd.n_b = Some(*nb);
                out.steps.push(sd);
            }
            None => out.steps.push(StepDiff { tool: tool.clone(), n_a: Some(*na), lines_a: read_lines(&da.join(la)).map_or(0, |v| v.len()), ..Default::default() }),
        }
    }
    for (tool, ord, nb, lb) in &kb {
        if !ka.iter().any(|(t, o, _, _)| t == tool && o == ord) {
            out.steps.push(StepDiff { tool: tool.clone(), n_b: Some(*nb), lines_b: read_lines(&db.join(lb)).map_or(0, |v| v.len()), ..Default::default() });
        }
    }
    Ok(out)
}

// ---- command line -------------------------------------------------------------------------------------------------------------------

fn opt(a: &[String], name: &str) -> Option<String> { a.iter().position(|x| x == name).and_then(|i| a.get(i + 1)).cloned() }

/// Positional arguments: everything that is not an option or the value of an option that takes one.
fn positional(a: &[String]) -> Vec<String> {
    let mut v = vec![];
    let mut skip = false;
    for x in a {
        if skip { skip = false; continue; }
        if x == "--project" || x == "--step" { skip = true; continue; }
        if x.starts_with("--") { continue; }
        v.push(x.clone());
    }
    v
}

const RUNS_USAGE: &str = "usage:\n  similera-cli runs list [--project <dir>] [--json]\n  similera-cli runs diff <run-a> <run-b> [--project <dir>] [--step <n|tool>] [--all]\n  similera-cli runs keep <run> [--off] [--project <dir>]\n  similera-cli runs rm <run> [--project <dir>]\nExit codes: 0 ok (diff: the runs are identical), 1 diff found differences, 2 usage or no such run, 3 a Keep run was not deleted.";

/// `println!` that does not panic when the reader closes the pipe (`runs diff ... | head`).
macro_rules! outln { ($($a:tt)*) => {{ use std::io::Write as _; let _ = writeln!(std::io::stdout(), $($a)*); }}; }

/// `runs list|diff|keep|rm`, see `RUNS_USAGE`. The project folder is `--project <dir>` or the current folder.
pub fn cli(a: &[String]) -> i32 {
    let Some(sub) = a.first().map(|s| s.as_str()) else { eprintln!("{RUNS_USAGE}"); return 2 };
    let rest = &a[1..];
    let proj = PathBuf::from(opt(rest, "--project").unwrap_or_else(|| ".".into()));
    let pos = positional(rest);
    match sub {
        "list" => {
            let infos = run_infos(&proj);
            if rest.iter().any(|x| x == "--json") {
                let v: Vec<serde_json::Value> = infos.iter().map(|r| serde_json::json!({ "id": r.id, "status": r.status, "target": r.target, "top": r.top, "started": r.started, "secs": r.secs,
                    "rc": r.rc, "keep": r.keep, "verbosity": r.verbosity, "pack": r.pack, "steps": r.steps, "bytes": dir_size(&r.dir) })).collect();
                outln!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
                return 0;
            }
            if infos.is_empty() { outln!("no runs in {}", proj.join("runs").display()); return 0; }
            outln!("{:<18} {:<8} {:<22} {:>3} {:>8} {:>8}  {:<4} {:<8} {}", "run", "status", "step", "rc", "seconds", "size", "keep", "level", "pack");
            for r in &infos {
                outln!("{:<18} {:<8} {:<22} {:>3} {:>8.1} {:>8}  {:<4} {:<8} {}", r.id, r.status, r.target, r.rc.map_or("-".into(), |x| x.to_string()), r.secs, fmt_size(dir_size(&r.dir)), if r.keep { "yes" } else { "" }, r.verbosity, r.pack);
            }
            0
        }
        "diff" => {
            if pos.len() != 2 { eprintln!("{RUNS_USAGE}"); return 2 }
            let d = match diff_runs(&proj, &pos[0], &pos[1]) { Ok(d) => d, Err(e) => { eprintln!("{e}"); return 2 } };
            let only = opt(rest, "--step");
            let all = rest.iter().any(|x| x == "--all");
            outln!("run {}  against  run {}   (time stamps, run ids, durations and temporary paths are masked)", d.a, d.b);
            for s in &d.steps {
                if let Some(o) = &only { if !(s.tool == *o || s.tool.starts_with(o.as_str()) || s.n_a.map(|n| n.to_string()) == Some(o.clone()) || s.n_b.map(|n| n.to_string()) == Some(o.clone())) { continue; } }
                let side = match (s.n_a, s.n_b) { (Some(_), None) => "only in A", (None, Some(_)) => "only in B", _ => "" };
                outln!("== step {}/{} {}: +{} -{} ({} / {} lines){}{}{}", s.n_a.map_or("-".into(), |n| n.to_string()), s.n_b.map_or("-".into(), |n| n.to_string()), s.tool, s.added, s.removed, s.lines_a, s.lines_b,
                    if side.is_empty() { "".into() } else { format!("  {side}") }, if s.coarse { "  (coarse: too many differences for an exact diff)" } else { "" }, s.skipped.as_ref().map_or("".into(), |t| format!("  SKIPPED: {t}")));
                for l in &s.lines {
                    if l.kind == Kind::Same && !all { continue; }
                    let (mark, n) = match l.kind { Kind::Same => (' ', l.b.unwrap_or(0)), Kind::Add => ('+', l.b.unwrap_or(0)), Kind::Del => ('-', l.a.unwrap_or(0)) };
                    outln!("{mark} {:>6}: {}", n + 1, l.text);
                }
            }
            if d.identical() { outln!("the runs are identical after masking"); 0 } else { outln!("+{} -{} lines", d.added(), d.removed()); 1 }
        }
        "keep" => {
            let Some(id) = pos.first() else { eprintln!("{RUNS_USAGE}"); return 2 };
            let on = !rest.iter().any(|x| x == "--off");
            match set_keep(&proj, id, on) { Ok(()) => { outln!("run {id}: Keep {}", if on { "on" } else { "off" }); 0 } Err(e) => { eprintln!("{e}"); 2 } }
        }
        "rm" => {
            let Some(id) = pos.first() else { eprintln!("{RUNS_USAGE}"); return 2 };
            match delete_run(&proj, id) { Ok(()) => { outln!("run {id} deleted"); 0 } Err(e @ RunError::Keep(_)) => { eprintln!("{e}"); 3 } Err(e) => { eprintln!("{e}"); 2 } }
        }
        _ => { eprintln!("{RUNS_USAGE}"); 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> { v.iter().map(|x| x.to_string()).collect() }

    #[test]
    fn mask_replaces_what_changes_between_runs() {
        assert_eq!(mask("Info: Router1 time 0.39s"), "Info: Router1 time <DUR>");
        assert_eq!(mask("Info: took 12 s in total"), "Info: took <DUR> s in total");
        assert_eq!(mask("[10:15:02] done (+1.234s)"), "[<TIME>] done (<DUR>)");
        assert_eq!(mask("started 2026-12-04T10:15:02"), "started <DATE>T<TIME>");
        assert_eq!(mask("log in C:\\Users\\x\\AppData\\Local\\Temp\\similera-1\\runs\\a.log"), "log in <TMP>");
        assert_eq!(mask("writing runs/20261204-101502/01-yosys.log"), "writing runs/<RUN>/01-yosys.log");
        assert_eq!(mask("run 20261204-101502-2 ok"), "run <RUN> ok");
        assert_eq!(mask("End of script. Logfile hash: 7b2a0c3b1d, CPU: user 0.09s system 0.02s, MEM: 27.61 MB peak"), "End of script. Logfile hash: <HASH>");
        assert_eq!(mask("CPU: user 0.09s system 0.02s"), "CPU: <CPU>");
        // what is content stays: frequencies, nanoseconds, counts, plain numbers
        assert_eq!(mask("Max frequency for clock 'clk': 155.28 MHz (PASS at 100.00 MHz)"), "Max frequency for clock 'clk': 155.28 MHz (PASS at 100.00 MHz)");
        assert_eq!(mask("path delay 6.44ns and 6.44 ns"), "path delay 6.44ns and 6.44 ns");
        assert_eq!(mask("  91 FDRE"), "  91 FDRE");
        assert_eq!(mask("Warning: signal 20261204 is wide"), "Warning: signal 20261204 is wide");
    }

    #[test]
    fn the_yosys_elapsed_time_prefix_is_dropped() {
        assert_eq!(mask("[00000.000049]  |  yosys -- Yosys Open SYnthesis Suite  |"), mask(" |  yosys -- Yosys Open SYnthesis Suite  |"));
        assert_eq!(mask("[00000.000000] "), "");
        assert_eq!(mask("[00012.345678] 1. Executing ABC pass."), "1. Executing ABC pass.");
        // not a prefix: other brackets stay
        assert_eq!(mask("[10:15:02] done"), "[<TIME>] done");
        assert_eq!(mask("[abc] x"), "[abc] x");
    }

    #[test]
    fn identical_text_has_no_differences() {
        let a = s(&["one", "two", "three"]);
        let (ops, coarse) = diff_lines(&a, &a);
        assert!(!coarse && ops.iter().all(|o| matches!(o, Op::Same(..))) && ops.len() == 3);
    }

    #[test]
    fn one_inserted_line_is_exactly_one_add() {
        let a = s(&["a", "b", "c", "d", "e"]);
        let b = s(&["a", "b", "WARN", "c", "d", "e"]);
        let (ops, _) = diff_lines(&a, &b);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Add(_))).collect::<Vec<_>>(), vec![&Op::Add(2)]);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Del(_))).count(), 0);
    }

    #[test]
    fn replaced_lines_in_the_middle_and_both_ends() {
        let a = s(&["x", "a", "b", "c", "y"]);
        let b = s(&["x", "a", "B", "c", "z", "y2"]);
        let (ops, coarse) = diff_lines(&a, &b);
        assert!(!coarse);
        // applying the ops to a gives b
        let mut out: Vec<String> = vec![];
        for o in &ops { match *o { Op::Same(i, _) => out.push(a[i].clone()), Op::Add(j) => out.push(b[j].clone()), Op::Del(_) => {} } }
        assert_eq!(out, b);
        // and the ops that delete are exactly the lines of a that are not in the common part
        let dels: Vec<usize> = ops.iter().filter_map(|o| if let Op::Del(i) = o { Some(*i) } else { None }).collect();
        assert_eq!(dels, vec![2, 4]);
    }

    #[test]
    fn diff_is_minimal_on_a_shuffled_block() {
        let a: Vec<String> = (0..60).map(|i| format!("line {i}")).collect();
        let mut b = a.clone();
        b.remove(10); b.remove(30); b.insert(5, "new one".into()); b.insert(50, "new two".into());
        let (ops, coarse) = diff_lines(&a, &b);
        assert!(!coarse);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Del(_))).count(), 2);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Add(_))).count(), 2);
    }

    #[test]
    fn empty_sides_and_the_coarse_fallback() {
        let a = s(&["a", "b"]);
        assert_eq!(diff_lines(&a, &[]).0, vec![Op::Del(0), Op::Del(1)]);
        assert_eq!(diff_lines(&[], &a).0, vec![Op::Add(0), Op::Add(1)]);
        // nothing in common and more edits than MAX_EDIT: coarse, still exact in the counts
        let x: Vec<String> = (0..1500).map(|i| format!("a{i}")).collect();
        let y: Vec<String> = (0..1500).map(|i| format!("b{i}")).collect();
        let (ops, coarse) = diff_lines(&x, &y);
        assert!(coarse);
        assert_eq!((ops.iter().filter(|o| matches!(o, Op::Del(_))).count(), ops.iter().filter(|o| matches!(o, Op::Add(_))).count()), (1500, 1500));
    }

    #[test]
    fn step_diff_masks_and_lists_context() {
        let a = s(&["Yosys start 10:00:01", "a", "b", "c", "d", "e", "f", "took 1.2s"]);
        let b = s(&["Yosys start 10:09:59", "a", "b", "c", "Warning: extra", "d", "e", "f", "took 3.4s"]);
        let d = diff_text("yosys", &a, &b);
        assert_eq!((d.added, d.removed), (1, 0));
        let changes: Vec<&DiffLine> = d.lines.iter().filter(|l| l.kind != Kind::Same).collect();
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].text.as_str(), changes[0].b), ("Warning: extra", Some(4)));
        // context: two same lines each side, not the whole log
        assert_eq!(d.lines.len(), 5);
        assert!(d.changed());
    }

    #[test]
    fn huge_logs_are_skipped_with_run_001() {
        let big: Vec<String> = vec![String::new(); MAX_LINES + 1];
        let d = diff_text("yosys", &big, &[]);
        assert!(d.skipped.as_deref().unwrap().contains("RUN-001") && d.changed());
    }

    #[test]
    fn ids_cannot_leave_the_runs_folder() {
        let d = crate::fsx::temp_dir().join(format!("similera-rd-res-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(d.join("runs").join("20261204-000001")).unwrap();
        assert!(resolve(&d, "20261204-000001").is_ok());
        for bad in ["", "..", "../x", "a/b", "a\\b", "20261204-000009", "C:"] { assert!(matches!(resolve(&d, bad), Err(RunError::NotFound(_))), "{bad}"); }
        let _ = crate::fsx::remove_dir_all(&d);
    }
}

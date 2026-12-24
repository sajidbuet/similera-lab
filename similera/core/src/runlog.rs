// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Run folder and per-step raw logs (spec 4.10, 9.8, 9.10). Every line a tool prints is appended, as raw bytes in arrival order, to
// runs/<id>/<nn>-<tool>.log and indexed in <nn>-<tool>.idx (16 bytes per line), so memory does not depend on log size and no line is dropped
// silently (the shell dropped everything after 20,000 lines).
use crate::fsx::PathExt as _;
use crate::cmdlog::CmdRecord;
use crate::timeutil;
use crate::fsx::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use web_time::Instant;

pub const IDX_MAGIC: &[u8; 8] = b"SIMLIDX1";
pub const IDX_HEADER: u64 = 16;
/// Default per-step cap: 64 MB (setting `log_cap_mb`, spec 9.7).
pub const DEFAULT_CAP: u64 = 64 * 1024 * 1024;
/// `len` field: top bit = stderr
const ERR_BIT: u32 = 1 << 31;

struct Inner {
    log: BufWriter<File>,
    idx: BufWriter<File>,
    offset: u64,
    lines: u64,
    bytes: u64,
    stored_lines: u64,
    dropped: u64,
    cap: u64,
    t0: Instant,
    /// last time the buffers were written to disk (a running step is readable from the Build Log within ~150 ms)
    flushed: Instant,
}

/// Writer of one step's log. Cloneable: the stdout and stderr reader threads of one process share it.
#[derive(Clone)]
pub struct StepLog { pub n: u32, pub log_path: PathBuf, inner: Arc<Mutex<Inner>> }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StepStats { pub lines: u64, pub bytes: u64, pub stored_bytes: u64, pub dropped_lines: u64 }

impl StepLog {
    pub fn create(dir: &Path, n: u32, file_stem: &str, cap: u64) -> std::io::Result<StepLog> {
        let log_path = dir.join(format!("{n:02}-{file_stem}.log"));
        let idx_path = dir.join(format!("{n:02}-{file_stem}.idx"));
        let log = BufWriter::new(File::create(&log_path)?);
        let mut idx = BufWriter::new(File::create(idx_path)?);
        idx.write_all(&[0u8; IDX_HEADER as usize])?; // header rewritten at finish
        Ok(StepLog { n, log_path, inner: Arc::new(Mutex::new(Inner { log, idx, offset: 0, lines: 0, bytes: 0, stored_lines: 0, dropped: 0, cap, t0: Instant::now(), flushed: Instant::now() })) })
    }

    /// Appends one raw line (with its own terminator, if it had one). Returns its 0-based line number in this step (counting dropped lines too).
    pub fn push_raw(&self, bytes: &[u8], stderr: bool) -> u32 {
        let mut g = self.inner.lock().unwrap();
        let n = g.lines;
        g.lines += 1;
        g.bytes += bytes.len() as u64;
        if g.offset + bytes.len() as u64 > g.cap { g.dropped += 1; return n as u32; }
        let t_ms = g.t0.elapsed().as_millis().min(u32::MAX as u128) as u32;
        let len = (bytes.len() as u32 & !ERR_BIT) | if stderr { ERR_BIT } else { 0 };
        let off = g.offset;
        let _ = g.log.write_all(bytes);
        let mut rec = [0u8; 16];
        rec[0..8].copy_from_slice(&off.to_le_bytes());
        rec[8..12].copy_from_slice(&len.to_le_bytes());
        rec[12..16].copy_from_slice(&t_ms.to_le_bytes());
        let _ = g.idx.write_all(&rec);
        g.offset += bytes.len() as u64;
        g.stored_lines += 1;
        if g.flushed.elapsed().as_millis() > 150 { let _ = g.log.flush(); let _ = g.idx.flush(); g.flushed = Instant::now(); }
        n as u32
    }

    /// Flushes both files, writes the index header and returns the statistics. If lines were dropped, a banner line is appended to the log
    /// (the cap is reached, so the banner is written after the cap, once, and is not counted in `lines`).
    pub fn finish(&self) -> StepStats {
        let mut g = self.inner.lock().unwrap();
        if g.dropped > 0 {
            let banner = format!("log truncated: {} lines not stored\n", g.dropped);
            let _ = g.log.write_all(banner.as_bytes());
        }
        let _ = g.log.flush();
        let _ = g.idx.flush();
        let mut head = [0u8; 16];
        head[0..8].copy_from_slice(IDX_MAGIC);
        head[8..12].copy_from_slice(&1u32.to_le_bytes());
        head[12..16].copy_from_slice(&(g.stored_lines as u32).to_le_bytes());
        let f = g.idx.get_mut();
        let _ = f.seek(SeekFrom::Start(0));
        let _ = f.write_all(&head);
        let _ = f.flush();
        StepStats { lines: g.lines, bytes: g.bytes, stored_bytes: g.offset, dropped_lines: g.dropped }
    }
}

/// One entry of the index of a stored log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdxEntry { pub offset: u64, pub len: u32, pub t_ms: u32, pub stderr: bool }

/// Reader of a stored step log. The index is a cache: if it is missing or inconsistent it is rebuilt by scanning the log (stream and time are then lost).
pub struct LogReader { file: File, pub entries: Vec<IdxEntry>, pub rebuilt: bool }

impl LogReader {
    pub fn open(log_path: &Path) -> std::io::Result<LogReader> {
        let file = File::open(log_path)?;
        let idx_path = log_path.with_extension("idx");
        let log_len = file.metadata()?.len();
        if let Some(e) = read_index(&idx_path, log_len) { return Ok(LogReader { file, entries: e, rebuilt: false }); }
        let entries = scan(log_path)?;
        Ok(LogReader { file, entries, rebuilt: true })
    }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    /// Raw bytes of line `n` including its terminator.
    pub fn raw(&mut self, n: usize) -> std::io::Result<Vec<u8>> {
        let e = self.entries[n];
        self.file.seek(SeekFrom::Start(e.offset))?;
        let mut b = vec![0u8; e.len as usize];
        self.file.read_exact(&mut b)?;
        Ok(b)
    }
    /// Display text of line `n`: lossy UTF-8, terminator removed, CSI escape sequences stripped.
    pub fn text(&mut self, n: usize) -> std::io::Result<String> { Ok(display(&self.raw(n)?)) }
    /// 0-based numbers of the lines that contain `needle` (case-sensitive substring of the display text).
    pub fn search(&mut self, needle: &str) -> std::io::Result<Vec<usize>> {
        let mut hits = vec![];
        for i in 0..self.entries.len() { if self.text(i)?.contains(needle) { hits.push(i); } }
        Ok(hits)
    }
}

/// Lossy UTF-8, no `\r`/`\n` at the end, CSI sequences (`ESC [ ... final`) removed.
pub fn display(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    let s = s.trim_end_matches(['\n', '\r']);
    if !s.contains('\u{1b}') { return s.to_string(); }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            it.next();
            while let Some(&d) = it.peek() { it.next(); if ('@'..='~').contains(&d) { break; } }
        } else { out.push(c); }
    }
    out
}

fn read_index(path: &Path, log_len: u64) -> Option<Vec<IdxEntry>> {
    let mut b = vec![];
    File::open(path).ok()?.read_to_end(&mut b).ok()?;
    if b.len() < IDX_HEADER as usize || &b[0..8] != IDX_MAGIC || u32::from_le_bytes(b[8..12].try_into().ok()?) != 1 { return None; }
    let count = u32::from_le_bytes(b[12..16].try_into().ok()?) as usize;
    if b.len() != IDX_HEADER as usize + count * 16 { return None; }
    let mut v = Vec::with_capacity(count);
    let mut end = 0u64;
    for r in b[IDX_HEADER as usize..].chunks_exact(16) {
        let offset = u64::from_le_bytes(r[0..8].try_into().ok()?);
        let raw_len = u32::from_le_bytes(r[8..12].try_into().ok()?);
        let len = raw_len & !ERR_BIT;
        if offset != end { return None; }
        end = offset + len as u64;
        v.push(IdxEntry { offset, len, t_ms: u32::from_le_bytes(r[12..16].try_into().ok()?), stderr: raw_len & ERR_BIT != 0 });
    }
    // a truncation banner may follow the last stored line
    if end > log_len { return None; }
    Some(v)
}

fn scan(path: &Path) -> std::io::Result<Vec<IdxEntry>> {
    let mut data = vec![];
    File::open(path)?.read_to_end(&mut data)?;
    let mut v = vec![];
    let mut start = 0usize;
    for (i, b) in data.iter().enumerate() {
        if *b == b'\n' { v.push(IdxEntry { offset: start as u64, len: (i + 1 - start) as u32, t_ms: 0, stderr: false }); start = i + 1; }
    }
    if start < data.len() { v.push(IdxEntry { offset: start as u64, len: (data.len() - start) as u32, t_ms: 0, stderr: false }); }
    Ok(v)
}

#[derive(Clone, Debug)]
pub struct StepRec { pub n: u32, pub tool: String, pub log: String, pub rc: Option<i32>, pub secs: f32, pub stats: StepStats }

/// A run folder `runs/<id>/` (spec 9.8).
pub struct Run {
    pub dir: PathBuf,
    pub id: String,
    pub target: String,
    pub top: String,
    pub cap: u64,
    /// verbosity level of the run (`normal`, `verbose`, `debug`; GS-12), written to run.json
    pub verbosity: String,
    /// id and pack.json SHA-256 of the device pack the run used (spec 9.8), when there was one
    pub pack: Option<(String, String)>,
    /// revision of that pack (run.json `pack.revision`)
    pub pack_rev: u32,
    started: Instant,
    started_iso: String,
    pub steps: Vec<StepRec>,
}

/// Name of a tool in file names: the flow label `nextpnr` is the program `nextpnr-himbaechel`.
pub fn file_stem(tool: &str) -> String { if tool == "nextpnr" { "nextpnr-himbaechel".into() } else { tool.to_string() } }

impl Run {
    pub fn create(project_dir: &Path, target: &str, top: &str) -> std::io::Result<Run> {
        let tm = timeutil::now();
        let root = project_dir.join("runs");
        crate::fsx::create_dir_all(&root)?;
        let mut id = tm.id();
        let mut k = 2;
        while root.join(&id).fs_exists() { id = format!("{}-{k}", tm.id()); k += 1; }
        let dir = root.join(&id);
        crate::fsx::create_dir_all(dir.join("steps"))?;
        crate::fsx::create_dir_all(dir.join("inputs"))?;
        let run = Run { dir, id, target: target.to_string(), top: top.to_string(), cap: DEFAULT_CAP, verbosity: "normal".into(), pack: None, pack_rev: 0, started: Instant::now(), started_iso: tm.iso(), steps: vec![] };
        run.write_json("running", None)?;
        Ok(run)
    }

    pub fn begin_step(&mut self, tool: &str) -> std::io::Result<StepLog> {
        let n = self.steps.len() as u32 + 1;
        let stem = file_stem(tool);
        let log = StepLog::create(&self.dir, n, &stem, self.cap)?;
        self.steps.push(StepRec { n, tool: stem.clone(), log: format!("{n:02}-{stem}.log"), rc: None, secs: 0.0, stats: StepStats::default() });
        Ok(log)
    }

    pub fn end_step(&mut self, log: &StepLog, rc: Option<i32>, secs: f32) {
        let stats = log.finish();
        if let Some(s) = self.steps.iter_mut().find(|s| s.n == log.n) { s.rc = rc; s.secs = secs; s.stats = stats; }
    }

    pub fn record(&self, r: &CmdRecord) {
        if let Ok(mut f) = crate::fsx::OpenOptions::new().create(true).append(true).open(self.dir.join("commands.jsonl")) { let _ = writeln!(f, "{}", r.to_line()); }
    }

    /// Copies a generated input (script, constraints, testbench) into `inputs/`; large files are kept as a head of `max_lines` lines.
    pub fn save_input(&self, src: &Path, max_lines: Option<usize>) {
        let Some(name) = src.file_name() else { return };
        let Ok(text) = crate::fsx::read(src) else { return };
        match max_lines {
            None => { let _ = crate::fsx::write(self.dir.join("inputs").join(name), text); }
            Some(n) => {
                let s = String::from_utf8_lossy(&text);
                let head: String = s.split_inclusive('\n').take(n).collect();
                let _ = crate::fsx::write(self.dir.join("inputs").join(format!("{}.head", name.to_string_lossy())), head);
            }
        }
    }

    /// Writes the pack's manifest and templates into `inputs/pack/` (spec 5.1.5: the run keeps its own copy; the shipped file may change later).
    pub fn save_pack_snapshot(&self, files: &[(String, String)]) {
        let d = self.dir.join("inputs").join("pack");
        if crate::fsx::create_dir_all(&d).is_err() { return; }
        for (name, text) in files {
            // names come from the pack's own manifest: keep only the last path component
            let Some(n) = std::path::Path::new(name).file_name() else { continue };
            let _ = crate::fsx::write(d.join(n), text);
        }
    }

    pub fn write_step_script(&self, n: u32, tool: &str, text: &str) {
        let _ = crate::fsx::write(self.dir.join("steps").join(format!("{n:02}-{}.cmd", file_stem(tool))), text);
    }

    pub fn finish(&self, status: &str, failed_step: Option<u32>) { let _ = self.write_json(status, failed_step); }

    /// Rewrites run.json as `running` (after the level or the pack was set on a freshly created run).
    pub fn write_now(&self) -> std::io::Result<()> { self.write_json("running", None) }

    fn write_json(&self, status: &str, failed_step: Option<u32>) -> std::io::Result<()> {
        let steps: Vec<serde_json::Value> = self.steps.iter().map(|s| serde_json::json!({
            "n": s.n, "tool": s.tool, "log": s.log, "rc": s.rc, "secs": (s.secs * 10.0).round() / 10.0,
            "lines": s.stats.lines, "bytes": s.stats.bytes, "stored_bytes": s.stats.stored_bytes, "dropped_lines": s.stats.dropped_lines })).collect();
        let mut j = serde_json::json!({
            "format": 1, "id": self.id, "target": self.target, "top": self.top, "status": status, "keep": false,
            "started": self.started_iso, "secs": (self.started.elapsed().as_secs_f32() * 10.0).round() / 10.0, "verbosity": self.verbosity, "steps": steps });
        if let Some(n) = failed_step { j["failed_step"] = serde_json::json!(n); }
        if let Some((id, sha)) = &self.pack { j["pack"] = serde_json::json!({ "id": id, "revision": self.pack_rev, "pack_json_sha256": sha }); }
        crate::fsx::write(self.dir.join("run.json"), serde_json::to_string_pretty(&j).unwrap_or_default())
    }
}

/// Is the run folder marked Keep? Either the `.keep` marker file (GS-11) or `"keep": true` in `run.json` counts.
pub fn is_keep(run_dir: &Path) -> bool {
    run_dir.join(".keep").fs_exists()
        || crate::fsx::read_to_string(run_dir.join("run.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["keep"].as_bool()).unwrap_or(false)
}

/// Marks or unmarks a run as Keep: the `.keep` marker file is created or removed, and `"keep"` in `run.json` (if there is one) is rewritten
/// to match, every other field of the file unchanged.
pub fn set_keep(run_dir: &Path, keep: bool) -> std::io::Result<()> {
    let marker = run_dir.join(".keep");
    if keep { crate::fsx::write(&marker, b"")?; } else if marker.fs_exists() { crate::fsx::remove_file(&marker)?; }
    let rj = run_dir.join("run.json");
    if let Ok(t) = crate::fsx::read_to_string(&rj) {
        if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&t) {
            if v.is_object() { v["keep"] = serde_json::json!(keep); crate::fsx::write(&rj, serde_json::to_string_pretty(&v).unwrap_or(t))?; }
        }
    }
    Ok(())
}

/// Keeps the newest `keep` runs of `<project>/runs/`; never deletes a run marked Keep (`is_keep`). Deletes only inside `runs/`.
pub fn prune(project_dir: &Path, keep: usize) -> usize {
    let root = project_dir.join("runs");
    let Ok(rd) = crate::fsx::read_dir(&root) else { return 0 };
    let mut ids: Vec<String> = rd.filter_map(|e| e.ok()).filter(|e| e.path().fs_is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
    ids.sort();
    let mut removed = 0;
    if ids.len() <= keep { return 0; }
    let excess = ids.len() - keep;
    for id in ids.into_iter().take(excess) {
        let p = root.join(&id);
        if is_keep(&p) || p.parent() != Some(root.as_path()) { continue; }
        if crate::fsx::remove_dir_all(&p).is_ok() { removed += 1; }
    }
    removed
}

// ---- reading runs back (Consoles, spec 4.10) ------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct StepSummary { pub n: u32, pub tool: String, pub log: String, pub rc: Option<i32>, pub secs: f32, pub lines: u64, pub dropped: u64 }

#[derive(Clone, Debug, PartialEq)]
pub struct RunSummary { pub id: String, pub dir: PathBuf, pub target: String, pub top: String, pub status: String, pub started: String, pub secs: f32, pub steps: Vec<StepSummary>,
    /// verbosity level the run used (`normal` when run.json has none, as for runs made before GS-12)
    pub verbosity: String }

/// `NN-tool.log` files of a run folder, in step order (a running step has a log but no entry in `run.json` yet).
fn step_logs(dir: &Path) -> Vec<(u32, String, String)> {
    let mut v: Vec<(u32, String, String)> = crate::fsx::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        let stem = name.strip_suffix(".log")?;
        let (n, tool) = stem.split_once('-')?;
        Some((n.parse::<u32>().ok()?, tool.to_string(), name.clone()))
    }).collect();
    v.sort();
    v
}

/// The runs of `<project>/runs/`, newest first. A damaged or missing `run.json` gives a run with status `unknown` and the steps found as files.
pub fn list_runs(project_dir: &Path) -> Vec<RunSummary> {
    let root = project_dir.join("runs");
    let mut out: Vec<RunSummary> = crate::fsx::read_dir(&root).into_iter().flatten().flatten().filter(|e| e.path().fs_is_dir()).map(|e| {
        let dir = e.path();
        let id = e.file_name().to_string_lossy().to_string();
        let j: Option<serde_json::Value> = crate::fsx::read_to_string(dir.join("run.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let s = |k: &str| j.as_ref().and_then(|v| v[k].as_str()).unwrap_or("").to_string();
        let mut steps: Vec<StepSummary> = j.as_ref().and_then(|v| v["steps"].as_array()).map(|a| a.iter().map(|x| StepSummary {
            n: x["n"].as_u64().unwrap_or(0) as u32, tool: x["tool"].as_str().unwrap_or("").to_string(), log: x["log"].as_str().unwrap_or("").to_string(),
            rc: x["rc"].as_i64().map(|r| r as i32), secs: x["secs"].as_f64().unwrap_or(0.0) as f32, lines: x["lines"].as_u64().unwrap_or(0), dropped: x["dropped_lines"].as_u64().unwrap_or(0) }).collect()).unwrap_or_default();
        for (n, tool, log) in step_logs(&dir) {
            if !steps.iter().any(|s| s.n == n) { steps.push(StepSummary { n, tool, log, rc: None, secs: 0.0, lines: 0, dropped: 0 }); }
        }
        steps.sort_by_key(|s| s.n);
        RunSummary { id, target: s("target"), top: s("top"), status: if j.is_some() { s("status") } else { "unknown".into() }, started: s("started"), secs: j.as_ref().and_then(|v| v["secs"].as_f64()).unwrap_or(0.0) as f32, steps, dir, verbosity: { let v = s("verbosity"); if v.is_empty() { "normal".into() } else { v } } }
    }).collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = crate::fsx::temp_dir().join(format!("similera-test-{name}-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn roundtrip_with_crlf_and_no_final_newline() {
        let d = tmp("crlf");
        let log = StepLog::create(&d, 1, "t", DEFAULT_CAP).unwrap();
        let input: Vec<&[u8]> = vec![b"one\r\n", b"two\n", b"\n", b"last without newline"];
        for (i, l) in input.iter().enumerate() { assert_eq!(log.push_raw(l, i % 2 == 1) as usize, i); }
        let st = log.finish();
        assert_eq!(st.lines, 4);
        let file = crate::fsx::read(&log.log_path).unwrap();
        assert_eq!(file, input.concat());
        let mut r = LogReader::open(&log.log_path).unwrap();
        assert!(!r.rebuilt);
        assert_eq!(r.len(), 4);
        assert_eq!(r.text(0).unwrap(), "one");
        assert_eq!(r.text(2).unwrap(), "");
        assert_eq!(r.text(3).unwrap(), "last without newline");
        assert!(r.entries[1].stderr && !r.entries[0].stderr);
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn missing_index_is_rebuilt() {
        let d = tmp("rebuild");
        let log = StepLog::create(&d, 1, "t", DEFAULT_CAP).unwrap();
        for l in ["a\n", "bb\n", "ccc\n"] { log.push_raw(l.as_bytes(), false); }
        log.finish();
        crate::fsx::remove_file(log.log_path.with_extension("idx")).unwrap();
        let mut r = LogReader::open(&log.log_path).unwrap();
        assert!(r.rebuilt);
        assert_eq!(r.len(), 3);
        assert_eq!(r.text(2).unwrap(), "ccc");
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn cap_stops_storing_and_counts() {
        let d = tmp("cap");
        let log = StepLog::create(&d, 1, "t", 100).unwrap();
        for _ in 0..30 { log.push_raw(b"0123456789\n", false); } // 11 bytes each, cap 100 -> 9 stored
        let st = log.finish();
        assert_eq!((st.lines, st.dropped_lines), (30, 21));
        assert_eq!(st.stored_bytes, 99);
        let text = crate::fsx::read_to_string(&log.log_path).unwrap();
        assert!(text.ends_with("log truncated: 21 lines not stored\n"));
        let r = LogReader::open(&log.log_path).unwrap();
        assert_eq!(r.len(), 9); // banner is not an indexed line
        let _ = crate::fsx::remove_dir_all(d);
    }

    #[test]
    fn ansi_is_stripped_for_display_only() {
        assert_eq!(display(b"\x1b[31mred\x1b[0m text\n"), "red text");
    }

    #[test]
    fn prune_keeps_newest_and_keep_flag() {
        let d = tmp("prune");
        for id in ["20261201-000001", "20261201-000002", "20261201-000003", "20261201-000004"] {
            let p = d.join("runs").join(id);
            crate::fsx::create_dir_all(&p).unwrap();
            crate::fsx::write(p.join("run.json"), if id.ends_with("1") { "{\"keep\":true}" } else { "{\"keep\":false}" }).unwrap();
        }
        assert_eq!(prune(&d, 2), 1); // 2 excess: the oldest is Keep (skipped), the second is deleted
        let left: Vec<String> = crate::fsx::read_dir(d.join("runs")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert!(left.contains(&"20261201-000001".to_string()) && !left.contains(&"20261201-000002".to_string()) && left.len() == 3);
        let _ = crate::fsx::remove_dir_all(d);
    }
    #[test]
    fn list_runs_reads_finished_and_running_runs() {
        let d = crate::fsx::temp_dir().join(format!("similera-lr-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        let mut a = Run::create(&d, "Run Synthesis", "top").unwrap();
        let l = a.begin_step("yosys").unwrap();
        l.push_raw(b"one\n", false); l.push_raw(b"two\n", true);
        a.end_step(&l, Some(0), 1.5);
        a.finish("ok", None);
        let mut b = Run::create(&d, "Run Implementation", "top").unwrap();
        let l2 = b.begin_step("nextpnr").unwrap();
        l2.push_raw(b"working\n", false);
        let v = list_runs(&d);
        assert_eq!(v.len(), 2);
        let (newest, oldest) = (&v[0], &v[1]);
        assert!(newest.id > oldest.id);
        assert_eq!(oldest.status, "ok");
        assert_eq!(oldest.steps.len(), 1);
        assert_eq!(oldest.steps[0].tool, "yosys");
        assert_eq!(oldest.steps[0].lines, 2);
        assert_eq!(newest.status, "running");
        assert_eq!(newest.steps.len(), 1, "a running step is found from its log file");
        assert_eq!(newest.steps[0].tool, "nextpnr-himbaechel");
        let _ = crate::fsx::remove_dir_all(&d);
    }}

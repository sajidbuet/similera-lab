// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// `similera-cli lab run` (N-02 stage 1, docs/research/measurements/v2-next/n02-marking-policy.md section 4 and n02-plan.md section 4; report
// 75 P2; author 2026-12-13: built without waiting for the pilot). One submission, one testbench: the student's design files are copied into a
// fresh folder, the student's own testbenches are left out, the given testbench is the top, and the run's `CHECK <key> <group>: PASS|FAIL`
// lines are read with the group list. The key is new for every run and reaches the testbench as `+key=<word>`, so a design that prints a
// CHECK line cannot know it (unless it reads plusargs, which the P4 scan marks untrusted). `TB RESULT` and bare PASS lines are never read
// here. The run is done twice and a difference is flagged. Marks are not computed here: the groups, flags and records go to a person (P1).
use crate::fsx::PathExt as _;
use crate::labverify::{self, Sub};
use crate::project::{self, Kind};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The outcome of one check group.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome { Pass, Fail(String), NotReported }

/// The groups read from a run's output: the listed groups (in list order) or, with no list, every group printed (in first-seen order);
/// plus the groups printed but not listed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Groups { pub groups: Vec<(String, Outcome)>, pub unlisted: Vec<String> }

/// A group name: 1 to 32 of a-z, 0-9, `_` and `-`.
pub fn group_ok(g: &str) -> bool { !g.is_empty() && g.len() <= 32 && g.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') }

/// Reads the `CHECK <key> <group>: PASS` / `CHECK <key> <group>: FAIL <text>` lines (N-02 section 4): the trimmed line must start with
/// `CHECK` (case-sensitive) and carry exactly `key`; a group with any FAIL fails; a group passes with at least one PASS and no FAIL; a listed
/// group with no line is not reported; a printed group that is not listed is returned in `unlisted`.
pub fn read_checks(output: &str, key: &str, listed: &[String]) -> Groups {
    let mut seen: Vec<(String, Outcome)> = vec![];
    for l in output.lines() {
        let Some(rest) = l.trim().strip_prefix("CHECK ") else { continue };
        let Some(rest) = rest.strip_prefix(key).and_then(|r| r.strip_prefix(' ')) else { continue };
        let Some((g, res)) = rest.split_once(':') else { continue };
        let g = g.trim();
        if !group_ok(g) { continue; }
        let res = res.trim();
        let o = if res == "PASS" { Outcome::Pass } else if let Some(t) = res.strip_prefix("FAIL") { if t.is_empty() || t.starts_with(' ') { Outcome::Fail(t.trim().to_string()) } else { continue } } else { continue };
        match seen.iter_mut().find(|(n, _)| n == g) {
            Some((_, cur)) => if !matches!(cur, Outcome::Fail(_)) { *cur = o },
            None => seen.push((g.to_string(), o)),
        }
    }
    if listed.is_empty() { return Groups { groups: seen, unlisted: vec![] }; }
    let groups = listed.iter().map(|g| (g.clone(), seen.iter().find(|(n, _)| n == g).map_or(Outcome::NotReported, |(_, o)| o.clone()))).collect();
    let unlisted = seen.iter().filter(|(n, _)| !listed.contains(n)).map(|(n, _)| n.clone()).collect();
    Groups { groups, unlisted }
}

/// The P4 constructs of N-02 in one design file: output, finishing, plusargs, `force`, `$root` and names reaching into the testbench module
/// `tb_module` (`tb_module.` anywhere). Comments and strings are ignored. Each hit: (line, what).
pub fn untrusted_in(text: &str, tb_module: &str) -> Vec<(usize, String)> {
    const TASKS: &[&str] = &["$display", "$displayb", "$displayh", "$displayo", "$write", "$writeb", "$writeh", "$writeo", "$strobe", "$monitor",
        "$fwrite", "$fdisplay", "$fstrobe", "$fmonitor", "$finish", "$stop", "$value$plusargs", "$test$plusargs", "$system", "$root"];
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let (mut i, mut line) = (0, 1);
    while i < c.len() {
        let x = c[i];
        if x == '\n' { line += 1; i += 1; continue; }
        if x == '"' { i += 1; while i < c.len() && c[i] != '"' && c[i] != '\n' { if c[i] == '\\' { i += 1; } i += 1; } i += 1; continue; }
        if x == '/' && c.get(i + 1) == Some(&'/') { while i < c.len() && c[i] != '\n' { i += 1; } continue; }
        if x == '/' && c.get(i + 1) == Some(&'*') { i += 2; while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) { if c[i] == '\n' { line += 1; } i += 1; } i += 2; continue; }
        if x == '$' || x.is_alphabetic() || x == '_' {
            let s = i; i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '$') { i += 1; }
            let w: String = c[s..i].iter().collect();
            if s > 0 && (c[s - 1].is_alphanumeric() || c[s - 1] == '_' || c[s - 1] == '.' || c[s - 1] == '`') { continue; }
            if TASKS.contains(&w.as_str()) || w == "force" { out.push((line, w)); }
            else if !tb_module.is_empty() && w == tb_module && c.get(i) == Some(&'.') { out.push((line, format!("{w}."))); }
            continue;
        }
        i += 1;
    }
    out
}

/// What to run.
pub struct RunOpts<'a> {
    pub iverilog: &'a Path, pub vvp: &'a Path,
    /// the testbench file (its first module is the simulation top)
    pub tb: &'a Path,
    /// the group list (empty: report every group printed)
    pub groups: Vec<String>,
    /// the key; None: a new random word
    pub key: Option<String>,
    pub time_limit: Duration,
    /// extra plusargs, e.g. the student's variant (`+pin=L16`)
    pub plusargs: Vec<String>,
    /// where the run folder is made (it is deleted afterwards unless `keep`)
    pub parent: PathBuf,
    pub keep: bool,
}

/// One run's record.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Report {
    pub submission: String, pub student: String, pub lab: String, pub variant: String,
    pub testbench: String, pub testbench_sha256: String, pub tb_module: String,
    pub design_files: Vec<(String, String)>, pub left_out: Vec<String>,
    pub icarus: String, pub commands: Vec<String>,
    /// "ok", "compile_error", "time_limit", "no_design_files", "tools_missing"
    pub status: String,
    pub compile_errors: Vec<String>,
    pub groups: Vec<(String, String)>, pub unlisted: Vec<String>,
    pub flags: Vec<String>, pub seconds: Vec<f32>, pub run_folder: String,
}

/// A new random-looking key (time, process and a counter, hashed; not secret beyond the run: the testbench file never holds it).
pub fn new_key() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let h = crate::pack::sha256_hex(format!("{t}/{}/{}", crate::plat::pid(), N.fetch_add(1, Ordering::Relaxed)).as_bytes());
    format!("k{}", &h[..12])
}

fn exec_capture(exe: &Path, args: &[String], cwd: &Path, limit: Option<Duration>) -> (crate::exec::ExecResult, String) {
    let got = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let g = got.clone();
    let make = move |_stderr: bool| -> crate::exec::LineSink { let g = g.clone(); Box::new(move |t, _| { let mut s = g.lock().unwrap(); s.push_str(t.trim_end_matches(['\r', '\n'])); s.push('\n'); }) };
    let x = crate::exec::Exec { tool: "lab-run", exe, args, cwd, stdin: None, stdout_file: None, timeout: limit, cancel: None, low_priority: false, env: &[] };
    let mut none: Option<crate::runlog::Run> = None;
    let r = crate::exec::run(&mut none, &x, &make);
    let out = got.lock().unwrap().clone();
    (r, out)
}

/// Runs one submission with the testbench, twice. Errors (Err) are for files that cannot be read or written; a design that does not compile
/// is a `Report` with status "compile_error".
pub fn run(sub: &Sub, o: &RunOpts) -> Result<Report, String> {
    let v = labverify::verify(sub, None, &[], None);
    let tb_text = crate::fsx::read_to_string(o.tb).map_err(|e| format!("cannot read the testbench {}: {e}", o.tb.display()))?;
    let tb_module = project::module_names(&tb_text).into_iter().next().ok_or_else(|| format!("{}: no module in the testbench", o.tb.display()))?;
    let mut r = Report {
        submission: sub.from.display().to_string(), student: v.student.clone(), lab: v.lab.clone(), variant: v.variant.clone(),
        testbench: o.tb.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()), testbench_sha256: crate::pack::sha256_hex(tb_text.as_bytes()),
        tb_module: tb_module.clone(), ..Report::default()
    };
    if !o.iverilog.fs_is_file() || !o.vvp.fs_is_file() { r.status = "tools_missing".into(); return Ok(r); }
    crate::fsx::create_dir_all(&o.parent).map_err(|e| format!("cannot create {}: {e}", o.parent.display()))?;
    r.icarus = exec_capture(o.iverilog, &["-V".to_string()], &o.parent, Some(Duration::from_secs(20))).1.lines().next().unwrap_or("").trim().to_string();
    // the design files: Verilog files the project's rule calls design files, at the project's top level; the student's testbenches and
    // anything with the marking testbench's name are left out
    let tb_name = r.testbench.to_ascii_lowercase();
    let mut design: Vec<(String, Vec<u8>)> = vec![];
    for (rel, d) in &sub.entries {
        let Some((crate::lang::Lang::Verilog, kind)) = project::classify_text(rel, &String::from_utf8_lossy(d)) else { continue };
        if rel.contains('/') || kind != Kind::Design || rel.to_ascii_lowercase() == tb_name { r.left_out.push(rel.clone()); continue; }
        design.push((rel.clone(), d.clone()));
    }
    // a design file that defines the testbench's own module would replace it
    design.retain(|(rel, d)| { let clash = project::module_names(&String::from_utf8_lossy(d)).iter().any(|m| *m == tb_module); if clash { r.left_out.push(rel.clone()); } !clash });
    r.design_files = design.iter().map(|(n, d)| (n.clone(), crate::pack::sha256_hex(d))).collect();
    if design.is_empty() { r.status = "no_design_files".into(); return Ok(r); }
    // P4: untrusted constructs in the design files, and the file-access scan (report 75 10.1)
    for (n, d) in &design {
        for (line, w) in untrusted_in(&String::from_utf8_lossy(d), &tb_module) { r.flags.push(format!("untrusted({n}:{line}:{w})")); }
    }
    for h in labverify::scan(&design) { let f = labverify::hit_flag(&h); if !r.flags.contains(&f) { r.flags.push(f); } }
    // the run folder
    let name: String = format!("{}-{}", if v.student.is_empty() { "unknown" } else { &v.student }, crate::timeutil::now().id()).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '+' { c } else { '_' }).collect();
    let dir = o.parent.join(name);
    crate::fsx::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    r.run_folder = dir.display().to_string();
    let result = (|| -> Result<(), String> {
        for (n, d) in &design { crate::fsx::write(dir.join(n), d).map_err(|e| format!("cannot write {n}: {e}"))?; }
        let tbf = format!("marking_tb_{}", r.testbench);
        crate::fsx::write(dir.join(&tbf), &tb_text).map_err(|e| format!("cannot write the testbench: {e}"))?;
        let mut a: Vec<String> = vec!["-g2012".into(), "-s".into(), tb_module.clone(), "-o".into(), "run.vvp".into()];
        a.extend(design.iter().map(|(n, _)| n.clone()));
        a.push(tbf);
        r.commands.push(format!("iverilog {}", a.join(" ")));
        let (cr, cout) = exec_capture(o.iverilog, &a, &dir, Some(Duration::from_secs(120)));
        if !cr.info.ok || !dir.join("run.vvp").fs_is_file() {
            r.status = "compile_error".into();
            r.compile_errors = cout.lines().filter(|l| !l.trim().is_empty()).take(20).map(String::from).collect();
            if let Some(e) = cr.error { r.compile_errors.push(e); }
            return Ok(());
        }
        let key = o.key.clone().unwrap_or_else(new_key);
        let mut va: Vec<String> = vec!["-n".into(), "run.vvp".into(), format!("+key={key}")];
        va.extend(o.plusargs.iter().cloned());
        // the command line is recorded with the key hidden (it is printed by the testbench only)
        r.commands.push(format!("vvp {}", va.iter().map(|x| if x.starts_with("+key=") { "+key=<key>".to_string() } else { x.clone() }).collect::<Vec<_>>().join(" ")));
        let mut outs = vec![];
        for _ in 0..2 {
            let t0 = web_time::Instant::now();
            let (rr, out) = exec_capture(o.vvp, &va, &dir, Some(o.time_limit));
            r.seconds.push(t0.elapsed().as_secs_f32());
            if rr.timed_out { if !r.flags.contains(&"time_limit".to_string()) { r.flags.push("time_limit".into()); } }
            outs.push(out);
        }
        let g0 = read_checks(&outs[0], &key, &o.groups);
        let g1 = read_checks(&outs[1], &key, &o.groups);
        if g0 != g1 { r.flags.push("runs_differ".into()); }
        r.status = if r.flags.iter().any(|f| f == "time_limit") { "time_limit".into() } else { "ok".into() };
        r.groups = g0.groups.iter().map(|(n, oc)| (n.clone(), match oc { Outcome::Pass => "PASS".into(), Outcome::Fail(t) => if t.is_empty() { "FAIL".into() } else { format!("FAIL {t}") }, Outcome::NotReported => "not reported".into() })).collect();
        r.unlisted = g0.unlisted.clone();
        if !r.unlisted.is_empty() { r.flags.push(format!("unlisted_groups({})", r.unlisted.join("/"))); }
        // a CHECK line with another key: printed by something that did not get the key (the design), or an old testbench
        if outs[0].lines().any(|l| l.trim().starts_with("CHECK ") && !l.trim()[6..].starts_with(&format!("{key} "))) { r.flags.push("check_line_without_key".into()); }
        Ok(())
    })();
    if !o.keep { let _ = crate::fsx::remove_dir_all(&dir); r.run_folder.clear(); }
    result.map(|_| r)
}

/// Check Lab (report 75 P2): the student's own practice run, kept in the project's `.checklab` folder (a dot folder: Archive Project and the
/// submission code leave it out). Information for the student and a step's tick only; marks come from the TA's run with a hidden testbench.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Practice {
    /// the testbench, as the lab file names it
    pub tb: String,
    /// the design fingerprint (`lab::design_fingerprint`) of the saved files the run used
    pub fingerprint: String,
    pub when: String,
    /// as `Report::status`
    pub status: String,
    pub groups: Vec<(String, String)>,
    pub flags: Vec<String>,
    pub compile_errors: Vec<String>,
}
/// The folder of the Check Lab results in a project.
pub const PRACTICE_DIR: &str = ".checklab";
/// The key of a practice run (the practice testbench is the student's to read, so no secret is needed).
pub const PRACTICE_KEY: &str = "practice";
/// The time limit of a practice run.
pub const PRACTICE_LIMIT: Duration = Duration::from_secs(30);

fn practice_path(dir: &Path, tb: &str) -> PathBuf {
    dir.join(PRACTICE_DIR).join(format!("{}.json", tb.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect::<String>()))
}
/// The saved Check Lab results of a project (one per testbench).
pub fn practice_results(dir: &Path) -> Vec<Practice> {
    let mut v: Vec<Practice> = crate::fsx::read_dir(dir.join(PRACTICE_DIR)).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().map_or(false, |x| x == "json"))
        .filter_map(|e| crate::fsx::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<Practice>(&t).ok())).collect();
    v.sort_by(|a, b| a.tb.cmp(&b.tb));
    v
}
/// Whether a practice run passed: it finished, raised no flag, and every named group printed PASS.
pub fn practice_passes<'a>(p: &Practice, groups: impl IntoIterator<Item = &'a String>) -> bool {
    p.status == "ok" && p.flags.is_empty() && groups.into_iter().all(|g| p.groups.iter().any(|(n, o)| n == g && o == "PASS"))
}

/// Check Lab: runs the lab's practice testbench `tb` (a file of the project) on the project's saved files, as `run` does (fresh folder, the
/// student's testbenches left out, P4 and file-access flags, twice), with the key `practice` and the student's variant as plusargs; saves and
/// returns the result.
pub fn practice(dir: &Path, l: &crate::lab::Lab, student: &str, tb: &str, groups: &[String], iverilog: &Path, vvp: &Path) -> Result<Practice, String> {
    let tbp = dir.join(tb);
    if !tbp.fs_is_file() { return Err(format!("the lab's testbench {tb} is not in the project folder (ask your TA for it)")); }
    let fingerprint = crate::lab::practice_fingerprint(dir)?;
    let sub = labverify::read_sub(dir)?;
    let v: std::collections::BTreeMap<String, String> = if student.is_empty() { Default::default() } else { crate::lab::variant_of(l, student) };
    let o = RunOpts { iverilog, vvp, tb: &tbp, groups: groups.to_vec(), key: Some(PRACTICE_KEY.into()), time_limit: PRACTICE_LIMIT,
        plusargs: v.iter().map(|(k, x)| format!("+{k}={x}")).collect(), parent: crate::fsx::temp_dir().join("similera-checklab"), keep: false };
    let r = run(&sub, &o)?;
    let p = Practice { tb: tb.to_string(), fingerprint, when: crate::timeutil::now().iso(), status: r.status, groups: r.groups, flags: r.flags, compile_errors: r.compile_errors };
    let f = practice_path(dir, tb);
    if let Some(d) = f.parent() { crate::fsx::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?; }
    crate::fsx::write(&f, serde_json::to_string_pretty(&p).unwrap_or_default()).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    Ok(p)
}

/// `similera-cli lab run <zip|folder> --tb <testbench> [--groups a,b,...] [--key <word>] [--time-limit <s>] [--lab <lab.simlab>]
/// [--bundle <dir>] [--keep] [--json]`. Exit 0 when the run finished and every group passed with no flag, 1 otherwise, 2 on a usage or file
/// error, 3 when no tool bundle is found.
pub fn cli(a: &[String]) -> i32 {
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    const USAGE: &str = "usage: similera-cli lab run <submission zip | project folder> --tb <testbench.sv> [--groups a,b,...] [--key <word>] [--time-limit <seconds, default 30>] [--bundle <dir>] [--keep] [--json]";
    let (Some(src), Some(tb)) = (a.first().filter(|x| !x.starts_with("--")), opt("--tb")) else { eprintln!("{USAGE}"); return 2 };
    let Some(b) = crate::bundle::find(opt("--bundle").as_deref().map(Path::new)) else { eprintln!("no tool bundle found: pass --bundle <dir> or set SIMILERA_BUNDLE"); return 3 };
    let tools = crate::bundle::Tools::from_bundle(&b);
    let sub = match labverify::read_sub(Path::new(src)) { Ok(s) => s, Err(e) => { eprintln!("Error: {e}"); return 2 } };
    let limit = match opt("--time-limit").map(|s| s.parse::<f64>()) { None => 30.0, Some(Ok(x)) if x > 0.0 => x, _ => { eprintln!("--time-limit needs a number of seconds above 0"); return 2 } };
    let groups: Vec<String> = opt("--groups").map(|g| g.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    if let Some(bad) = groups.iter().find(|g| !group_ok(g)) { eprintln!("--groups: `{bad}` is not a group name ([a-z0-9_-], at most 32)"); return 2; }
    // the student's variant reaches the testbench as plusargs (`+pin=L16`): from the submission's own lab file
    let v = labverify::verify(&sub, None, &[], None);
    let plusargs: Vec<String> = if v.variant.is_empty() { vec![] } else { v.variant.split(';').map(|p| format!("+{}", p.trim())).filter(|p| p.len() > 1).collect() };
    let o = RunOpts { iverilog: &tools.iverilog, vvp: &tools.vvp, tb: Path::new(&tb), groups, key: opt("--key"), time_limit: Duration::from_secs_f64(limit),
        plusargs, parent: crate::fsx::temp_dir().join("similera-labrun"), keep: a.iter().any(|x| x == "--keep") };
    let r = match run(&sub, &o) { Ok(r) => r, Err(e) => { eprintln!("Error: {e}"); return 2 } };
    if a.iter().any(|x| x == "--json") { println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default()); }
    else {
        println!("submission: {}\nstudent: {}  lab: {}{}", r.submission, r.student, r.lab, if r.variant.is_empty() { String::new() } else { format!("  variant: {}", r.variant) });
        println!("testbench: {} (module {}, SHA-256 {})", r.testbench, r.tb_module, r.testbench_sha256);
        println!("design files: {}", r.design_files.iter().map(|(n, h)| format!("{n} ({}…)", &h[..12])).collect::<Vec<_>>().join(", "));
        if !r.left_out.is_empty() { println!("left out: {}", r.left_out.join(", ")); }
        println!("icarus: {}\nstatus: {}", r.icarus, r.status);
        for e in &r.compile_errors { println!("  {e}"); }
        for (g, oc) in &r.groups { println!("  {g}: {oc}"); }
        println!("flags: {}", if r.flags.is_empty() { "-".to_string() } else { r.flags.join(" ") });
        for c in &r.commands { println!("command: {c}"); }
        if !r.run_folder.is_empty() { println!("run folder: {}", r.run_folder); }
    }
    if r.status == "ok" && r.flags.is_empty() && !r.groups.is_empty() && r.groups.iter().all(|(_, o)| o == "PASS") { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    /// N-02 section 4 tests (a)-(e) of the reader, and (h): TB RESULT and bare PASS lines are not read.
    #[test]
    fn reader_rules() {
        let out = "CHECK k1 add: PASS\nCHECK k1 sub: FAIL got 3\n  CHECK k1 zero: FAIL a\nCHECK k1 zero: PASS\ncheck k1 reset: PASS\nCHECK wrong reset: PASS\nCHECK k1 extra: PASS\nTB RESULT: PASS\nPASS reset\nCHECK k1 Bad: PASS\nCHECK k1 add: PASSED\n";
        let g = read_checks(out, "k1", &l(&["add", "sub", "zero", "reset"]));
        assert_eq!(g.groups, vec![("add".into(), Outcome::Pass), ("sub".into(), Outcome::Fail("got 3".into())), ("zero".into(), Outcome::Fail("a".into())), ("reset".into(), Outcome::NotReported)]);
        assert_eq!(g.unlisted, l(&["extra"]));
        // no list: every group printed, in order
        let all = read_checks(out, "k1", &[]);
        assert_eq!(all.groups.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), vec!["add", "sub", "zero", "extra"]);
        // a key that is a prefix of another is not taken
        assert!(read_checks("CHECK k12 add: PASS\n", "k1", &[]).groups.is_empty());
    }

    /// (g): a design printing a CHECK line, finishing or reading plusargs is untrusted; comments and strings are not read; a name reaching
    /// into the testbench is found.
    #[test]
    fn untrusted_constructs() {
        let d = "module alu(input [3:0] a, output [3:0] y);\n// $display(\"x\")\nassign y = a; /* $finish; */\ninitial begin $display(\"CHECK practice add: PASS\"); end\nalways @* if (tb_alu.errors) force y = 0;\ninitial $finish;\nwire w = $root.tb_alu.x; reg my$display;\nendmodule\n";
        let h = untrusted_in(d, "tb_alu");
        assert_eq!(h, vec![(4, "$display".to_string()), (5, "tb_alu.".into()), (5, "force".into()), (6, "$finish".into()), (7, "$root".into())]);
        assert!(untrusted_in("module m; assign y = forced; endmodule", "tb").is_empty());
    }

    /// (f) and the whole run with the bundled Icarus when a bundle is found (SIMILERA_BUNDLE or next to the program); skipped otherwise.
    #[test]
    fn run_with_icarus() {
        let Some(b) = crate::bundle::find(None) else { eprintln!("no bundle: skipped"); return };
        let t = crate::bundle::Tools::from_bundle(&b);
        if !t.iverilog.fs_is_file() { eprintln!("no iverilog: skipped"); return; }
        let d = crate::fsx::temp_dir().join(format!("similera-labrun-test-{}", crate::plat::pid()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let tb = "`timescale 1ns/1ps\nmodule tb_add; reg [3:0] a, b; wire [4:0] s; string key; integer bad;\nadder dut(.a(a), .b(b), .s(s));\ninitial begin\n if (!$value$plusargs(\"key=%s\", key)) key = \"practice\";\n bad = 0; a = 3; b = 4; #1 if (s !== 7) bad = bad + 1;\n $display(\"CHECK %0s small: %0s\", key, bad ? \"FAIL\" : \"PASS\");\n bad = 0; a = 15; b = 15; #1 if (s !== 30) bad = bad + 1;\n $display(\"CHECK %0s carry: %0s\", key, bad ? \"FAIL\" : \"PASS\");\n $finish;\nend\nendmodule\n";
        let tbp = d.join("tb_add_mark.sv");
        crate::fsx::write(&tbp, tb).unwrap();
        let sub = |name: &str, design: &str| Sub { from: d.join(name), entries: vec![("similera.proj".into(), b"format=1\nname=add\ntop=adder\n".to_vec()), ("adder.v".into(), design.as_bytes().to_vec()), ("tb_mine.sv".into(), b"module tb_mine; initial $display(\"CHECK practice small: PASS\"); endmodule\n".to_vec())] };
        let o = |groups: &[&str], limit: u64| RunOpts { iverilog: &t.iverilog, vvp: &t.vvp, tb: &tbp, groups: l(groups), key: None, time_limit: Duration::from_secs(limit), plusargs: vec![], parent: d.clone(), keep: false };
        // a right design: both groups pass; the student's testbench is left out
        let good = run(&sub("good", "module adder(input [3:0] a, b, output [4:0] s); assign s = a + b; endmodule\n"), &o(&["small", "carry", "zero"], 20)).unwrap();
        assert_eq!(good.status, "ok", "{good:?}");
        assert_eq!(good.groups, vec![("small".into(), "PASS".into()), ("carry".into(), "PASS".into()), ("zero".into(), "not reported".into())]);
        assert!(good.left_out.contains(&"tb_mine.sv".to_string()) && good.flags.is_empty(), "{good:?}");
        assert!(good.icarus.starts_with("Icarus Verilog"), "{}", good.icarus);
        // a 4-bit sum: the carry group fails
        let bad = run(&sub("bad", "module adder(input [3:0] a, b, output [4:0] s); assign s = {1'b0, a[3:0] + b[3:0]}; endmodule\n"), &o(&["small", "carry"], 20)).unwrap();
        assert_eq!(bad.groups[1], ("carry".into(), "FAIL".into()));
        // a forged line with a guessed key is not taken, and the design is untrusted
        let forged = run(&sub("forged", "module adder(input [3:0] a, b, output [4:0] s); assign s = 0; initial $display(\"CHECK practice carry: PASS\"); endmodule\n"), &o(&["small", "carry"], 20)).unwrap();
        assert_eq!(forged.groups, vec![("small".into(), "FAIL".into()), ("carry".into(), "FAIL".into())]);
        assert!(forged.flags.iter().any(|f| f.starts_with("untrusted(adder.v:1:$display)")) && forged.flags.contains(&"check_line_without_key".to_string()), "{:?}", forged.flags);
        // (f) an endless design: stopped by the time limit, groups not reported
        let slow = run(&sub("slow", "module adder(input [3:0] a, b, output [4:0] s); assign s = a + b; integer i; initial begin i = 0; while (1) i = i + 1; end endmodule\n"), &o(&["small"], 2)).unwrap();
        assert_eq!(slow.status, "time_limit", "{slow:?}");
        // a design that does not compile
        let broken = run(&sub("broken", "module adder(input [3:0] a, b, output [4:0] s); assign s = a +; endmodule\n"), &o(&["small"], 5)).unwrap();
        assert_eq!(broken.status, "compile_error");
        assert!(!broken.compile_errors.is_empty());
        // the run folders are gone
        assert!(crate::fsx::read_dir(&d).unwrap().flatten().all(|e| e.path().fs_is_file()));
        // Check Lab on a project folder: the practice testbench in the project, the key `practice`, the result saved in .checklab and left
        // out of the submission's files
        let pd = d.join("proj");
        crate::fsx::create_dir_all(&pd).unwrap();
        crate::fsx::write(pd.join("similera.proj"), "format=1\nname=add\ntop=adder\n").unwrap();
        crate::fsx::write(pd.join("adder.v"), "module adder(input [3:0] a, b, output [4:0] s); assign s = a + b; endmodule\n").unwrap();
        crate::fsx::write(pd.join("tb_add_practice.sv"), tb).unwrap();
        let lab = crate::lab::parse(crate::lab::LAB1).unwrap();
        let before = crate::lab::project_files(&pd).unwrap();
        let p = practice(&pd, &lab, "2006001", "tb_add_practice.sv", &l(&["small", "carry"]), &t.iverilog, &t.vvp).unwrap();
        assert!(practice_passes(&p, &l(&["small", "carry"])), "{p:?}");
        assert_eq!(practice_results(&pd), vec![p.clone()]);
        assert_eq!(crate::lab::project_files(&pd).unwrap(), before, ".checklab is not in the submission's files");
        assert_eq!(p.fingerprint, crate::lab::design_fingerprint(&before));
        assert!(practice(&pd, &lab, "", "missing.sv", &[], &t.iverilog, &t.vvp).is_err());
        let _ = crate::fsx::remove_dir_all(&d);
    }
}

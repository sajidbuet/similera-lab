// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Shared tool runner (spec 43, F0 and 4.10): runs one bundle tool as a separate program with the IDE's minimal environment, streams
// its lines to a caller-supplied sink, and writes the run folder records (step log, step script, `commands.jsonl`). The flow runner
// (`flow.rs`) and the programmer (`hw.rs`) both call `run`; the metacharacter rule for generated `.cmd` files (FLW-002) lives here only.
// No GUI types: the caller supplies a `LineSink` per stream and an optional cancel flag.
use crate::fsx::PathExt as _;
use crate::cmdlog::{command_line, CmdRecord};
use crate::runlog::{self, Run, StepLog};
use crate::timeutil;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration; use web_time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct RunInfo { pub ok: bool, pub rc: Option<i32>, pub secs: f32 }

/// What to run. `stdin` and `stdout_file` are redirections done by the runner (no shell is involved).
pub struct Exec<'a> {
    pub tool: &'a str,
    pub exe: &'a Path,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub stdin: Option<&'a Path>,
    pub stdout_file: Option<&'a Path>,
    pub timeout: Option<Duration>,
    pub cancel: Option<&'a AtomicBool>,
    /// start the program below normal priority (Windows), so the PC and SIMILERA stay responsive while it runs (live board simulation)
    pub low_priority: bool,
    /// extra environment on top of the minimal one; a `PATH` entry is put in front of the minimal PATH (Verilator and g++ need their DLL folders)
    pub env: &'a [(String, String)],
}

#[derive(Debug, Clone)]
pub struct ExecResult {
    pub info: RunInfo,
    /// the program was started (false: missing exe, a redirect file could not be opened, spawn failed)
    pub started: bool,
    pub timed_out: bool,
    pub cancelled: bool,
    /// why the program was not started, in words for the user
    pub error: Option<String>,
}

/// Called once per output line with the text (lossy-decoded) and the step-log reference `(step, line)` when a run folder is written.
pub type LineSink = Box<dyn FnMut(&str, Option<(u32, u32)>) + Send>;

/// An argument or path can be written into a `.cmd` script when it holds no double quote and no line break (spec 4.10, review 49 B2):
/// every token is written inside double quotes, `%` is doubled, and delayed expansion is switched off, so `&`, `|`, `<`, `>`, `^`, `!`,
/// spaces and parentheses (all legal in Windows folder names) are plain characters. Anything else is refused with FLW-002.
pub fn cmd_safe(a: &str) -> bool { !a.contains(['"', '\n', '\r']) }

pub fn fwd(p: &Path) -> String { p.display().to_string().replace('\\', "/") }

/// One token as the script writes it: inside double quotes, with `%` written `%%`.
fn q(s: &str) -> String { format!("\"{}\"", s.replace('%', "%%")) }

/// A `.cmd` script that repeats the step by hand with the IDE's minimal environment (spec 4.10, "Run in terminal"). It is not written
/// (a comment explains why) when an argument, the working folder or a redirected file holds a double quote or a line break. The program
/// itself was started without a shell and is not affected.
pub fn step_script(exe: &Path, args: &[String], cwd: &Path, stdin: Option<&Path>, stdout_file: Option<&Path>) -> String {
    let paths_ok = [Some(exe), Some(cwd), stdin, stdout_file].iter().flatten().all(|p| cmd_safe(&p.display().to_string()));
    if !paths_ok || !args.iter().all(|a| cmd_safe(a)) {
        return "@echo off\r\nrem Step script not generated: an argument or path holds a double quote or a line break (FLW-002).\r\nrem The program itself was started without a shell and was not affected.\r\n".into();
    }
    let mut line = q(&exe.display().to_string());
    for a in args { line.push(' '); line.push_str(&q(a)); }
    if let Some(f) = stdin { line.push_str(&format!(" < {}", q(&f.display().to_string()))); }
    if let Some(f) = stdout_file { line.push_str(&format!(" > {}", q(&f.display().to_string()))); }
    format!("@echo off\r\nsetlocal DisableDelayedExpansion\r\nrem SIMILERA step script (generated). Same minimal environment as the IDE: SystemRoot, windir, TEMP, TMP and a PATH of the two Windows folders.\r\nrem Yosys crashes in its ABC step when TEMP or TMP are missing.\r\nset \"PATH=%SystemRoot%\\System32;%SystemRoot%\"\r\ncd /d {}\r\n{}\r\necho exit code %errorlevel%\r\n", q(&cwd.display().to_string()), line)
}
fn pump(rd: impl Read, stderr: bool, log: Option<StepLog>, mut sink: LineSink) {
    let mut br = BufReader::new(rd);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match br.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let n = log.as_ref().map(|l| (l.n, l.push_raw(&buf, stderr)));
                sink(&runlog::display(&buf), n);
            }
        }
    }
}

fn record(run: &Option<Run>, x: &Exec, name: &str, rc: Option<i32>, secs: f32) {
    if let Some(r) = run.as_ref() {
        r.record(&CmdRecord { format: 1, t: timeutil::now().iso(), tool: x.tool.into(), exe: name.into(), args: x.args.to_vec(), cwd: fwd(x.cwd), rc, secs: (secs * 10.0).round() / 10.0, env: "minimal".into() });
    }
}

/// Puts `child` in a job object that ends it when this program ends, also when this program is killed or crashes: a live board simulation has no
/// end of its own, and a tool left running would keep writing. One job per program, made at the first call; if Windows refuses, the tool still
/// runs (it only loses this guard).
#[cfg(windows)]
fn end_with_us(child: &std::process::Child) {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[repr(C)] struct Basic { per_process_time: i64, per_job_time: i64, limit_flags: u32, min_ws: usize, max_ws: usize, active: u32, affinity: usize, priority: u32, sched: u32 }
    #[repr(C)] struct Io { counters: [u64; 6] }
    #[repr(C)] struct Ext { basic: Basic, io: Io, process_mem: usize, job_mem: usize, peak_process_mem: usize, peak_job_mem: usize }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attr: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    }
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if j.is_null() { return 0; }
        let mut info: Ext = std::mem::zeroed();
        info.basic.limit_flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: the handle, never closed here, closes when this program ends
        if SetInformationJobObject(j, 9 /* JobObjectExtendedLimitInformation */, &info as *const Ext as *const c_void, std::mem::size_of::<Ext>() as u32) == 0 { return 0; }
        j as usize
    });
    if job != 0 { unsafe { AssignProcessToJobObject(job as *mut c_void, child.as_raw_handle() as *mut c_void); } }
}
/// Runs the program to its end (or to the timeout or cancel). One call is one logged step. `make_sink(stderr)` is called once per stream.
/// SIMILERA Web: a browser build has no processes; there `run` is `webhost::run` (the Worker's Icarus Verilog host).
#[cfg(target_arch = "wasm32")]
pub use crate::webhost::run;
#[cfg(not(target_arch = "wasm32"))]
pub fn run(run: &mut Option<Run>, x: &Exec, make_sink: &dyn Fn(bool) -> LineSink) -> ExecResult {
    let t0 = Instant::now();
    let name = x.exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let not_started = |run: &Option<Run>, rc: Option<i32>, why: String| {
        record(run, x, &name, rc, t0.elapsed().as_secs_f32());
        ExecResult { info: RunInfo { ok: false, rc, secs: t0.elapsed().as_secs_f32() }, started: false, timed_out: false, cancelled: false, error: Some(why) }
    };
    if !x.exe.fs_exists() {
        return not_started(run, None, format!("{name} not found at {}. Set the tool folder in Tools > Settings.", x.exe.display()));
    }
    let mut cmd = Command::new(x.exe);
    cmd.args(x.args).current_dir(x.cwd).env_clear();
    // Yosys crashes (access violation in its ABC step) when TEMP/TMP are missing, so the minimal environment keeps them.
    for k in ["SystemRoot", "windir", "TEMP", "TMP"] { if let Ok(v) = std::env::var(k) { cmd.env(k, v); } }
    let min_path = std::env::var("SystemRoot").map(|sr| format!("{sr}\\System32;{sr}")).unwrap_or_default();
    cmd.env("PATH", &min_path);
    for (k, v) in x.env {
        if k.eq_ignore_ascii_case("PATH") { cmd.env("PATH", format!("{v};{min_path}")); } else { cmd.env(k, v); }
    }
    cmd.stderr(Stdio::piped());
    match x.stdout_file {
        Some(f) => match std::fs::File::create(f) { Ok(h) => { cmd.stdout(Stdio::from(h)); } Err(e) => return not_started(run, None, format!("cannot create {}: {e}", f.display())) },
        None => { cmd.stdout(Stdio::piped()); }
    }
    match x.stdin {
        Some(f) => match std::fs::File::open(f) { Ok(h) => { cmd.stdin(Stdio::from(h)); } Err(e) => return not_started(run, None, format!("cannot open {}: {e} (run the earlier step first)", f.display())) },
        None => { cmd.stdin(Stdio::null()); }
    }
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000 | if x.low_priority { 0x0000_4000 } else { 0 }); } // CREATE_NO_WINDOW, BELOW_NORMAL_PRIORITY_CLASS
    let slog: Option<StepLog> = run.as_mut().and_then(|r| { r.write_step_script(r.steps.len() as u32 + 1, x.tool, &step_script(x.exe, x.args, x.cwd, x.stdin, x.stdout_file)); r.begin_step(x.tool).ok() });
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) { r.end_step(l, None, 0.0); }
            return not_started(run, None, format!("could not start {}: {e}", x.exe.display()));
        }
    };
    #[cfg(windows)]
    end_with_us(&child);
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() { let (l, s) = (slog.clone(), make_sink(false)); readers.push(std::thread::spawn(move || pump(out, false, l, s))); }
    if let Some(err) = child.stderr.take() { let (l, s) = (slog.clone(), make_sink(true)); readers.push(std::thread::spawn(move || pump(err, true, l, s))); }
    let (mut timed_out, mut cancelled) = (false, false);
    let status = loop {
        if x.cancel.map_or(false, |c| c.load(Ordering::Relaxed)) { let _ = child.kill(); let _ = child.wait(); cancelled = true; break None; }
        if x.timeout.map_or(false, |t| t0.elapsed() > t) { let _ = child.kill(); let _ = child.wait(); timed_out = true; break None; }
        match child.try_wait() { Ok(Some(s)) => break Some(s), Ok(None) => std::thread::sleep(Duration::from_millis(40)), Err(_) => break None }
    };
    for r in readers { let _ = r.join(); }
    let secs = t0.elapsed().as_secs_f32();
    let rc = status.and_then(|s| s.code());
    if let (Some(r), Some(l)) = (run.as_mut(), slog.as_ref()) {
        if let Some(f) = x.stdout_file { let n = crate::fsx::metadata(f).map(|m| m.len()).unwrap_or(0); l.push_raw(format!("stdout redirected to {} ({n} bytes)\n", fwd(f)).as_bytes(), false); }
        r.end_step(l, rc, secs);
    }
    record(run, x, &name, rc, secs);
    // B2-09: a program that Windows could not start or ended (0xC0000135 a missing DLL, ...) is reported in words; with the quiet error mode
    // (winerr::quiet_system_errors) this exit code is all there is, no dialog
    let error = if timed_out || cancelled { None } else { rc.and_then(|c| crate::winerr::exit_text(x.tool, c)) };
    ExecResult { info: RunInfo { ok: status.map_or(false, |s| s.success()), rc, secs }, started: true, timed_out, cancelled, error }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_quote_and_line_break_are_refused() {
        assert!(cmd_safe("C:/a b/c.bit"));
        for c in ["a&b", "100%", "a|b", "a>b", "a^b", "a!b", "(x)"] { assert!(cmd_safe(c), "{c}"); }
        for c in ["a\"b", "a\nb"] { assert!(!cmd_safe(c), "{c}"); }
    }
    #[test]
    fn script_quotes_everything_and_doubles_percent() {
        let s = step_script(Path::new("C:/t/o.exe"), &["--x".into(), "a&b 100%".into()], Path::new("C:/Users/a&b 100%/proj"), None, Some(Path::new("C:/o&p/out.json")));
        assert!(s.contains("setlocal DisableDelayedExpansion"));
        assert!(s.contains("cd /d \"C:/Users/a&b 100%%/proj\""), "{s}");
        assert!(s.contains("\"a&b 100%%\""), "{s}");
        assert!(s.contains("> \"C:/o&p/out.json\""), "{s}");
        let bad = step_script(Path::new("o.exe"), &["a\"b".into()], Path::new("."), None, None);
        assert!(bad.contains("FLW-002") && !bad.contains("a\"b"));
        let bad_cwd = step_script(Path::new("o.exe"), &[], Path::new("C:/x\ny"), None, None);
        assert!(bad_cwd.contains("FLW-002"));
    }
    #[test]
    fn generated_script_runs_in_a_folder_with_ampersand_and_percent() {
        // the acceptance case of spec 4.10: a project path that holds `&` and `%` and a space
        let base = crate::fsx::temp_dir().join(format!("similera-ex a&b 100%-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&base);
        crate::fsx::create_dir_all(&base).unwrap();
        let sysroot = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
        let exe = std::path::PathBuf::from(format!("{sysroot}\\System32\\cmd.exe"));
        let out = base.join("o&ut 5%.txt");
        let ping = std::path::PathBuf::from(format!("{sysroot}\\System32\\ping.exe"));
        let s = step_script(&ping, &["-n".into(), "1".into(), "127.0.0.1".into()], &base, None, Some(&out));
        let script = base.join("step.cmd");
        crate::fsx::write(&script, s).unwrap();
        use std::os::windows::process::CommandExt;
        let r = std::process::Command::new(&exe).raw_arg(format!("/s /c \"\"{}\"\"", script.display())).env_clear().env("SystemRoot", &sysroot).output().unwrap();
        let so = String::from_utf8_lossy(&r.stdout).to_string();
        assert!(so.contains("exit code 0"), "{so} / {}", String::from_utf8_lossy(&r.stderr));
        assert!(crate::fsx::read_to_string(&out).unwrap().contains("127.0.0.1"));
        let _ = crate::fsx::remove_dir_all(&base);
    }    #[test]
    fn missing_program_is_not_started() {
        let mut none: Option<Run> = None;
        let a: Vec<String> = vec![];
        let x = Exec { tool: "t", exe: Path::new("C:/no/such/tool.exe"), args: &a, cwd: Path::new("."), stdin: None, stdout_file: None, timeout: None, cancel: None, low_priority: false, env: &[] };
        let r = run(&mut none, &x, &|_| Box::new(|_, _| {}));
        assert!(!r.started && !r.info.ok && r.error.unwrap().contains("not found"));
    }
    #[test]
    fn runs_cmd_and_streams_lines() {
        let sysroot = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
        let exe = std::path::PathBuf::from(format!("{sysroot}\\System32\\cmd.exe"));
        let a: Vec<String> = vec!["/c".into(), "echo hello & echo oops 1>&2".into()];
        let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(bool, String)>::new()));
        let g = got.clone();
        let make = move |stderr: bool| -> LineSink { let g = g.clone(); Box::new(move |t, _| g.lock().unwrap().push((stderr, t.trim().to_string()))) };
        let x = Exec { tool: "cmd", exe: &exe, args: &a, cwd: Path::new("."), stdin: None, stdout_file: None, timeout: Some(Duration::from_secs(20)), cancel: None, low_priority: false, env: &[] };
        let mut none: Option<Run> = None;
        let r = run(&mut none, &x, &make);
        assert!(r.started && r.info.ok && r.info.rc == Some(0));
        let v = got.lock().unwrap().clone();
        assert!(v.iter().any(|(e, t)| !*e && t == "hello"), "{v:?}");
        assert!(v.iter().any(|(e, t)| *e && t.starts_with("oops")), "{v:?}");
    }
    #[test]
    fn timeout_kills_the_program() {
        let sysroot = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
        let exe = std::path::PathBuf::from(format!("{sysroot}\\System32\\ping.exe"));
        let a: Vec<String> = vec!["-n".into(), "30".into(), "127.0.0.1".into()];
        let x = Exec { tool: "ping", exe: &exe, args: &a, cwd: Path::new("."), stdin: None, stdout_file: None, timeout: Some(Duration::from_millis(400)), cancel: None, low_priority: false, env: &[] };
        let mut none: Option<Run> = None;
        let r = run(&mut none, &x, &|_| Box::new(|_, _| {}));
        assert!(r.started && r.timed_out && !r.info.ok);
    }
}

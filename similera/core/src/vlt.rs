// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Verilator as the board simulator's engine (author decision 2026-12-07: an optional fast engine beside Icarus). The generated board
// testbench is verilated with `--timing` (so its delays, the clock and the models run unchanged), compiled with g++ (C++20 coroutines) and
// linked statically. No make, no Python, no Perl: `verilator_bin.exe` and g++ are run directly.
// - Verilator's runtime (verilated.cpp, verilated_vcd_c.cpp, verilated_timing.cpp, verilated_threads.cpp) is compiled once per Verilator and
//   g++ into a cache folder; a design is verilated and compiled again only when the testbench text or a source changes (the stimulus is read
//   from a file at run time, so editing the timeline needs no new compile).
// - `-DVL_TIME_CONTEXT`: the time comes from the Verilator context. Without it the runtime falls back to `sc_time_stamp()`, which g++ on
//   Windows cannot leave undefined (no weak symbols), and a stub that asks the context recurses into a stack overflow [M].
// - Tracing: `--trace-depth 1` keeps the design's own signals out of the VCD; the testbench marks the signals it does not dump with
//   `tracing_off` (Verilator ignores the signal list of `$dumpvars` and would otherwise trace everything: 298 MB for 52 ms of vga-paddle [M]).
// Tools are looked up, in order: `SIMILERA_VERILATOR` (a folder with `bin\verilator_bin.exe` and `share\verilator`), the bundle's `oss`
// folder, the OSS CAD Suite in `%LOCALAPPDATA%\Programs\oss-cad-suite`; g++: `SIMILERA_CXX` (the g++.exe), the bundle's `mingw64\bin`, the
// scoop MinGW in `%USERPROFILE%\scoop\apps\mingw\current\bin`, then PATH. From rc.4 the bundle carries both (`oss\bin\verilator_bin.exe`,
// `oss\share\verilator`, `mingw64\`: tools\make-bundle.ps1), so a student PC needs neither installed.
use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

/// The programs the Verilator engine needs.
#[derive(Clone, Debug, PartialEq)]
pub struct VltTools {
    pub verilator: PathBuf,
    /// `share\verilator` (VERILATOR_ROOT)
    pub root: PathBuf,
    /// folder with the DLLs of `verilator_bin.exe` (the suite's `lib`)
    pub dll_dir: PathBuf,
    pub gpp: PathBuf,
}

fn suite(dir: &Path) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let (bin, root) = (dir.join("bin").join("verilator_bin.exe"), dir.join("share").join("verilator"));
    (bin.fs_is_file() && root.join("include").join("verilated.cpp").fs_is_file()).then(|| (bin, root, dir.join("lib")))
}

/// Find Verilator and g++ (see the module notes for the order); None names what is missing.
pub fn find(bundle: &Path) -> Result<VltTools, String> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(d) = env("SIMILERA_VERILATOR") { dirs.push(d); }
    dirs.push(bundle.join("oss"));
    if let Some(l) = env("LOCALAPPDATA") { dirs.push(l.join("Programs").join("oss-cad-suite")); }
    let (verilator, root, dll_dir) = dirs.iter().find_map(|d| suite(d))
        .ok_or_else(|| format!("Verilator was not found (looked in: {}). Install the OSS CAD Suite, or set SIMILERA_VERILATOR to its folder.", dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("; ")))?;
    let mut gpps: Vec<PathBuf> = vec![];
    if let Some(g) = env("SIMILERA_CXX") { gpps.push(g); }
    gpps.push(bundle.join("mingw64").join("bin").join("g++.exe"));
    if let Some(h) = env("USERPROFILE") { gpps.push(h.join("scoop").join("apps").join("mingw").join("current").join("bin").join("g++.exe")); }
    if let Some(path) = std::env::var_os("PATH") { gpps.extend(std::env::split_paths(&path).map(|d| d.join("g++.exe"))); }
    let gpp = gpps.iter().find(|g| g.fs_is_file()).cloned()
        .ok_or_else(|| "a C++ compiler (g++) was not found: Verilator needs one. Install MinGW-w64 GCC, or set SIMILERA_CXX to its g++.exe.".to_string())?;
    Ok(VltTools { verilator, root, dll_dir, gpp })
}

impl VltTools {
    /// The environment of the tools: VERILATOR_ROOT, and the DLL folders of verilator_bin and g++ in front of PATH.
    pub fn env(&self) -> Vec<(String, String)> {
        let gdir = self.gpp.parent().map(|p| p.display().to_string()).unwrap_or_default();
        vec![("VERILATOR_ROOT".into(), self.root.display().to_string()), ("PATH".into(), format!("{};{gdir}", self.dll_dir.display()))]
    }
}

/// What is built: the timing testbench (`--timing`: its delays, the clock and the models run in Verilator's scheduler; any design), or the
/// harness (`--no-timing`: a generated C++ loop drives the clock and the inputs, captures the VGA picture and writes the VCD; about six
/// times faster on `vga-paddle` [M], for designs without delays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Timing, Harness, /** N-08: the project's own testbench with `--timing --coverage` (line, branch, expression and toggle counts in coverage.dat) */ Coverage }

/// The text Verilator's output has when the design needs `--timing` (delays, event controls in procedural code): the harness cannot run it.
pub const NEEDS_TIMING: &str = "the design needs Verilator's timing (it has delays)";

/// Compiler flags of every C++ file (runtime and generated): C++20 (coroutines for `--timing`), VCD tracing for the timing testbench, the
/// time from the context.
pub fn cxx_flags(t: &VltTools, kind: Kind) -> Vec<String> {
    let timing = kind != Kind::Harness;
    let trace = kind == Kind::Timing;
    let mut v: Vec<String> = vec!["-std=gnu++20".into()];
    if timing { v.push("-fcoroutines".into()); }
    v.extend(["-O2", "-w", "-DVM_SC=0"].iter().map(|s| s.to_string()));
    v.push(format!("-DVM_COVERAGE={}", (kind == Kind::Coverage) as u8));
    v.push(format!("-DVM_TIMING={}", timing as u8));
    v.push(format!("-DVM_TRACE={}", trace as u8));
    v.push("-DVM_TRACE_FST=0".into());
    v.push(format!("-DVM_TRACE_VCD={}", trace as u8));
    v.extend(["-DVM_TRACE_SAIF=0", "-DVL_TIME_CONTEXT"].iter().map(|s| s.to_string()));
    v.push(format!("-I{}", t.root.join("include").display()));
    v.push(format!("-I{}", t.root.join("include").join("vltstd").display()));
    v
}

/// Verilator's own options for the board testbench (`Timing`, with its own `main`) or the harness's top (`Harness`, our `main`).
pub fn verilator_args(kind: Kind, top: &str, mdir: &Path, sources: &[PathBuf], include: &Path) -> Vec<String> {
    let k: &[&str] = match kind {
        Kind::Timing => &["--cc", "--main", "--timing", "--trace-vcd", "--trace-depth", "1"],
        Kind::Harness => &["--cc", "--no-timing", "-O3"],
        Kind::Coverage => &["--cc", "--main", "--timing", "--coverage"],
    };
    let mut a: Vec<String> = k.iter().map(|s| s.to_string()).collect();
    a.extend(["--timescale", "1ns/1ps", "-Wno-fatal", "-Wno-lint", "-Wno-style", "-Wno-ZERODLY", "--top-module", top, "--prefix", "Vtb"].iter().map(|s| s.to_string()));
    a.push(format!("-D{}", crate::boardsim::SIM_DEFINE));
    a.push("-Mdir".into()); a.push(mdir.display().to_string());
    a.push(format!("-I{}", include.display()));
    a.extend(sources.iter().map(|s| s.display().to_string()));
    a
}

/// The runtime files compiled once into the cache.
pub fn runtime_files(kind: Kind) -> &'static [&'static str] {
    match kind { Kind::Timing => &["verilated", "verilated_vcd_c", "verilated_timing", "verilated_threads"], Kind::Harness => &["verilated", "verilated_threads"], Kind::Coverage => &["verilated", "verilated_timing", "verilated_threads", "verilated_cov"] }
}

fn stamp(p: &Path) -> String {
    crate::fsx::metadata(p).map(|m| format!("{}:{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()))).unwrap_or_default()
}

/// A short hex key of some text (for cache folder names; stable within one build of SIMILERA).
pub fn key(parts: &[&str]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts { p.hash(&mut h); }
    format!("{:016x}", h.finish())
}

/// The runtime cache folder of these tools and this kind (under `%LOCALAPPDATA%\SIMILERA`, else the temp folder).
pub fn runtime_dir(t: &VltTools, kind: Kind) -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| crate::fsx::temp_dir());
    let k = key(&[&stamp(&t.verilator), &t.gpp.display().to_string(), &stamp(&t.gpp), &cxx_flags(t, kind).join(" ")]);
    base.join("SIMILERA").join("verilator-rt").join(k)
}

/// One g++ call, outside the run log (the compiles run in parallel); returns the output lines on failure.
fn gpp(t: &VltTools, args: &[String], cwd: &Path, cancel: Option<&std::sync::atomic::AtomicBool>) -> Result<(), Vec<String>> {
    let env = t.env();
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let l2 = lines.clone();
    let make = move |_e: bool| -> crate::exec::LineSink { let l = l2.clone(); Box::new(move |s: &str, _| l.lock().unwrap().push(s.trim_end().to_string())) };
    let x = crate::exec::Exec { tool: "g++", exe: &t.gpp, args, cwd, stdin: None, stdout_file: None, timeout: Some(std::time::Duration::from_secs(600)), cancel, low_priority: false, env: &env };
    let r = crate::exec::run(&mut None, &x, &make);
    if r.info.ok { Ok(()) } else {
        let mut v = lines.lock().unwrap().clone();
        if let Some(e) = r.error { v.push(e); }
        if r.cancelled { v.push("stopped".into()); }
        Err(v)
    }
}

/// Compile `jobs` (source, object) in parallel, a few at a time.
fn compile_all(t: &VltTools, kind: Kind, jobs: &[(PathBuf, PathBuf)], extra: &[String], cwd: &Path, cancel: Option<&std::sync::atomic::AtomicBool>) -> Result<(), Vec<String>> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let flags = cxx_flags(t, kind);
    for chunk in jobs.chunks(n) {
        let errs: Vec<Vec<String>> = std::thread::scope(|sc| {
            let hs: Vec<_> = chunk.iter().map(|(src, obj)| {
                let mut a = flags.clone();
                a.extend(extra.iter().cloned());
                a.extend(["-c".to_string(), src.display().to_string(), "-o".into(), obj.display().to_string()]);
                sc.spawn(move || gpp(t, &a, cwd, cancel))
            }).collect();
            hs.into_iter().filter_map(|h| h.join().ok().and_then(|r| r.err())).collect()
        });
        if let Some(e) = errs.into_iter().next() { return Err(e); }
    }
    Ok(())
}

/// The runtime objects of a kind, compiled now if the cache does not have them.
pub fn runtime(t: &VltTools, kind: Kind, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<Vec<PathBuf>, String> {
    let dir = runtime_dir(t, kind);
    let files = runtime_files(kind);
    let objs: Vec<PathBuf> = files.iter().map(|n| dir.join(format!("{n}.o"))).collect();
    if objs.iter().all(|o| o.fs_is_file()) && dir.join("ok").fs_is_file() { return Ok(objs); }
    log(&format!("  Verilator: compiling its runtime once for this PC (about 10 to 25 s) into {}", dir.display()));
    crate::fsx::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let jobs: Vec<(PathBuf, PathBuf)> = files.iter().map(|n| (t.root.join("include").join(format!("{n}.cpp")), dir.join(format!("{n}.o")))).collect();
    compile_all(t, kind, &jobs, &[], &dir, cancel).map_err(|e| format!("compiling Verilator's runtime failed:\n{}", e.join("\n")))?;
    let _ = crate::fsx::write(dir.join("ok"), "");
    Ok(objs)
}

/// Result of [`build`].
#[derive(Clone, Debug)]
pub struct Built { pub exe: PathBuf, pub cached: bool, pub secs: f32, pub kind: Kind }

/// The cache key of a design's program: the kind, the testbench text (with the harness's C++), each source (path and text), the tools and
/// the flags.
pub fn design_key(t: &VltTools, kind: Kind, tb: &str, sources: &[(PathBuf, String)]) -> String {
    let mut texts = vec![format!("{kind:?}"), tb.to_string()];
    for (p, s) in sources { texts.push(p.display().to_string()); texts.push(s.clone()); }
    texts.push(stamp(&t.verilator));
    texts.push(format!("{}|{}", t.gpp.display(), stamp(&t.gpp)));
    texts.push(cxx_flags(t, kind).join(" "));
    texts.push(format!("-D{}", crate::boardsim::SIM_DEFINE));   // the Verilator options that change the program (2026-12-07)
    key(&texts.iter().map(|s| s.as_str()).collect::<Vec<_>>())
}

/// Where the program of a key is (or will be) in `cache`.
pub fn exe_path(cache: &Path, key: &str) -> PathBuf { cache.join(key).join("sim.exe") }

/// Verilate, compile and link the top `tb` (module `top`; for the harness with the C++ `main_cpp`) with the design `sources` (path, text as on
/// disk) into `<cache>/<key>/sim.exe`, or reuse it when nothing changed. The last few builds are kept in `cache`. For the harness, a design
/// that needs timing gives an error that starts with `NEEDS_TIMING`.
pub fn build(t: &VltTools, kind: Kind, cache: &Path, tb: &Path, top: &str, main_cpp: Option<&str>, sources: &[(PathBuf, String)], include: &Path,
             run: &mut Option<crate::runlog::Run>, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<Built, String> {
    build_pgo(t, kind, cache, tb, top, main_cpp, sources, include, false, run, cancel, log)
}

/// The training run of a PGO build (report 74, round 9): this much simulated time with the inputs at rest (switches, buttons and settings at
/// their start values), through the harness's stimulus file. 10 ms took 1.5 to 1.7 s for the samples [M].
pub const PGO_TRAIN_NS: u64 = 10_000_000;

/// [`build`], and with `pgo` (the harness only; the caller puts the choice into the cache key): after the plain program is linked, the C++
/// is compiled again with `-fprofile-generate`, that program runs `PGO_TRAIN_NS` with the inputs at rest, and the C++ is compiled a third
/// time with the profile (`-fprofile-use`). Measured on the samples: +10 to +19 % cycles a second, about 43 s more build time, the same VCD
/// (report 74). Any failure of these steps keeps the plain program and says so in the log.
pub fn build_pgo(t: &VltTools, kind: Kind, cache: &Path, tb: &Path, top: &str, main_cpp: Option<&str>, sources: &[(PathBuf, String)], include: &Path,
                 pgo: bool, run: &mut Option<crate::runlog::Run>, cancel: Option<&std::sync::atomic::AtomicBool>, log: &mut dyn FnMut(&str)) -> Result<Built, String> {
    let t0 = web_time::Instant::now();
    let mut tb_text = crate::fsx::read_to_string(tb).map_err(|e| format!("cannot read {}: {e}", tb.display()))?;
    if let Some(m) = main_cpp { tb_text.push_str(m); }
    let k = design_key(t, kind, &tb_text, sources);
    let exe = exe_path(cache, &k);
    let dir = cache.join(&k);
    if exe.fs_is_file() {
        let _ = crate::fsx::write(dir.join("used"), "");   // touch: the last used builds are kept
        return Ok(Built { exe, cached: true, secs: t0.elapsed().as_secs_f32(), kind });
    }
    let rt = runtime(t, kind, cancel, log)?;
    let _ = crate::fsx::remove_dir_all(&dir);
    let obj = dir.join("obj");
    crate::fsx::create_dir_all(&obj).map_err(|e| format!("cannot create {}: {e}", obj.display()))?;
    // 1. verilate
    let mut all = vec![tb.to_path_buf()];
    all.extend(sources.iter().map(|(p, _)| p.clone()));
    let a = verilator_args(kind, top, &obj, &all, include);
    let env = t.env();
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, Option<(u32, u32)>)>::new()));
    let l2 = lines.clone();
    let make = move |_e: bool| -> crate::exec::LineSink { let l = l2.clone(); Box::new(move |s: &str, n| l.lock().unwrap().push((s.trim_end().to_string(), n))) };
    let x = crate::exec::Exec { tool: "verilator", exe: &t.verilator, args: &a, cwd: &dir, stdin: None, stdout_file: None, timeout: Some(std::time::Duration::from_secs(300)), cancel, low_priority: false, env: &env };
    let r = crate::exec::run(run, &x, &make);
    if kind == Kind::Harness {
        let all_lines: Vec<String> = lines.lock().unwrap().iter().map(|(s, _)| s.clone()).collect();
        if let Some(l) = all_lines.iter().find(|s| s.contains("STMTDLY") || s.contains("NEEDTIMING") || s.contains("--timing")) {
            let _ = crate::fsx::remove_dir_all(&dir);
            return Err(format!("{NEEDS_TIMING}: {}", l.trim()));
        }
    }
    if !r.info.ok {
        let errs: Vec<String> = lines.lock().unwrap().iter().map(|(s, _)| s.clone()).filter(|s| s.contains("%Error")).take(20).collect();
        return Err(format!("Verilator did not accept the design{}:\n{}", r.error.map_or(String::new(), |e| format!(" ({e})")), errs.join("\n")));
    }
    if let Some(m) = main_cpp { crate::fsx::write(obj.join("similera_main.cpp"), m).map_err(|e| format!("cannot write the harness: {e}"))?; }
    log(&format!("  Verilator: verilated in {:.1} s; compiling the C++ ...", t0.elapsed().as_secs_f32()));
    // 2. compile the generated C++ in parallel
    let mut jobs: Vec<(PathBuf, PathBuf)> = crate::fsx::read_dir(&obj).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |x| x == "cpp")).map(|p| { let o = p.with_extension("o"); (p, o) }).collect();
    jobs.sort();
    compile_all(t, kind, &jobs, &[format!("-I{}", obj.display())], &obj, cancel).map_err(|e| format!("compiling the verilated design failed:\n{}", e.into_iter().take(30).collect::<Vec<_>>().join("\n")))?;
    // 3. link, statically (no MinGW DLLs needed to run it)
    let mut la: Vec<String> = jobs.iter().map(|(_, o)| o.display().to_string()).collect();
    la.extend(rt.iter().map(|o| o.display().to_string()));
    if kind == Kind::Harness { la.push("-lwinmm".into()); }   // the harness's timeBeginPeriod (live pacing)
    la.extend(["-static".to_string(), "-o".into(), exe.display().to_string()]);
    gpp(t, &la, &dir, cancel).map_err(|e| format!("linking the simulation failed:\n{}", e.join("\n")))?;
    if pgo && kind == Kind::Harness {
        let t1 = web_time::Instant::now();
        log(&format!("  Verilator: built in {:.1} s; profile-guided build (PGO): an instrumented build, a training run of {} ms, a build with the profile ...", t1.duration_since(t0).as_secs_f32(), PGO_TRAIN_NS / 1_000_000));
        match pgo_rebuild(t, &dir, &obj, &jobs, &rt, &exe, include, cancel) {
            Ok(()) => log(&format!("  Verilator: PGO done in {:.1} s", t1.elapsed().as_secs_f32())),
            Err(e) => {
                log(&format!("  Verilator: PGO failed, the plain build is used: {e}"));
                // the objects are the instrumented or profiled ones now: link the plain program again from a clean compile
                compile_all(t, kind, &jobs, &[format!("-I{}", obj.display())], &obj, cancel).map_err(|e| format!("compiling the verilated design failed:\n{}", e.into_iter().take(30).collect::<Vec<_>>().join("\n")))?;
                gpp(t, &la, &dir, cancel).map_err(|e| format!("linking the simulation failed:\n{}", e.join("\n")))?;
            }
        }
    }
    let _ = crate::fsx::write(dir.join("used"), "");
    prune(cache, 3);
    Ok(Built { exe, cached: false, secs: t0.elapsed().as_secs_f32(), kind })
}

/// PGO's three steps for a harness build (see [`build_pgo`]); `exe` is replaced only by a program built with the profile.
/// `cwd`: the project folder (the harness names its model files relative to it, as in a run).
fn pgo_rebuild(t: &VltTools, dir: &Path, obj: &Path, jobs: &[(PathBuf, PathBuf)], rt: &[PathBuf], exe: &Path, cwd: &Path, cancel: Option<&std::sync::atomic::AtomicBool>) -> Result<(), String> {
    let inc = format!("-I{}", obj.display());
    let link = |extra: &str, out: &Path| -> Result<(), String> {
        let mut la: Vec<String> = jobs.iter().map(|(_, o)| o.display().to_string()).collect();
        la.extend(rt.iter().map(|o| o.display().to_string()));
        la.extend([extra.to_string(), "-lwinmm".into(), "-static".into(), "-o".into(), out.display().to_string()]);
        gpp(t, &la, dir, cancel).map_err(|e| e.join("\n"))
    };
    for e in crate::fsx::read_dir(obj).map_err(|e| e.to_string())?.flatten() { if e.path().extension().map_or(false, |x| x == "gcda") { let _ = crate::fsx::remove_file(e.path()); } }
    compile_all(t, Kind::Harness, jobs, &[inc.clone(), "-fprofile-generate".into()], obj, cancel).map_err(|e| e.join("\n"))?;
    let train = dir.join("pgo-train.exe");
    link("-fprofile-generate", &train)?;
    // the training run: no input changes, the VCD and the frames into the build folder (removed after)
    let tdir = dir.join("pgo-train");
    let _ = crate::fsx::remove_dir_all(&tdir);
    crate::fsx::create_dir_all(tdir.join("vga")).map_err(|e| e.to_string())?;
    let stim = tdir.join("stim.txt");
    crate::fsx::write(&stim, format!("{PGO_TRAIN_NS} -1 0\n")).map_err(|e| e.to_string())?;
    let fw = |p: &Path| crate::exec::fwd(p);
    let args = crate::boardsim::harness::args(&fw(&stim), None, &fw(&tdir.join("train.vcd")), &fw(&tdir.join("vga")), 1);
    let env = t.env();
    let x = crate::exec::Exec { tool: "verilated", exe: &train, args: &args, cwd, stdin: None, stdout_file: None, timeout: Some(std::time::Duration::from_secs(300)), cancel, low_priority: false, env: &env };
    let r = crate::exec::run(&mut None, &x, &|_e: bool| -> crate::exec::LineSink { Box::new(|_: &str, _| {}) });
    let _ = crate::fsx::remove_dir_all(&tdir);
    let _ = crate::fsx::remove_file(&train);
    if !r.info.ok { return Err(format!("the training run failed{}", r.error.map_or(String::new(), |e| format!(" ({e})")))); }
    compile_all(t, Kind::Harness, jobs, &[inc, "-fprofile-use".into(), "-fprofile-correction".into(), "-Wno-missing-profile".into()], obj, cancel).map_err(|e| e.join("\n"))?;
    link("-fprofile-use", exe)
}
/// Keep the `keep` most recently used builds in `cache`.
fn prune(cache: &Path, keep: usize) {
    let Ok(rd) = crate::fsx::read_dir(cache) else { return };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_dir())
        .map(|p| (crate::fsx::metadata(p.join("used")).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p)).collect();
    v.sort();
    let n = v.len().saturating_sub(keep);
    for (_, p) in v.into_iter().take(n) { let _ = crate::fsx::remove_dir_all(p); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verilator_arguments_and_flags() {
        let t = VltTools { verilator: "v/bin/verilator_bin.exe".into(), root: "v/share/verilator".into(), dll_dir: "v/lib".into(), gpp: "m/bin/g++.exe".into() };
        let a = verilator_args(Kind::Timing, "tb", Path::new("o"), &["tb.v".into(), "d.v".into()], Path::new("p"));
        for w in ["--timing", "--main", "--trace-vcd", "--timescale"] { assert!(a.iter().any(|x| x == w), "{w}"); }
        assert!(a.windows(2).any(|w| w[0] == "--trace-depth" && w[1] == "1"));
        assert_eq!(&a[a.len() - 2..], &["tb.v".to_string(), "d.v".to_string()]);
        let h = verilator_args(Kind::Harness, "top", Path::new("o"), &["w.v".into()], Path::new("p"));
        assert!(h.iter().any(|x| x == "--no-timing") && !h.iter().any(|x| x == "--main" || x == "--trace-vcd"));
        let f = cxx_flags(&t, Kind::Timing);
        assert!(f.contains(&"-DVL_TIME_CONTEXT".to_string()) && f.contains(&"-fcoroutines".to_string()));
        let g = cxx_flags(&t, Kind::Harness);
        assert!(g.contains(&"-DVM_TIMING=0".to_string()) && !g.contains(&"-fcoroutines".to_string()));
        assert_eq!(runtime_files(Kind::Harness), &["verilated", "verilated_threads"]);
        let e = t.env();
        assert!(e.iter().any(|(k, v)| k == "PATH" && v.contains("lib") && v.contains("bin")));
        assert_ne!(key(&["a", "b"]), key(&["ab"]));
    }
}

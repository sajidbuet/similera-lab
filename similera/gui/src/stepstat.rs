// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//
// U-3b (author go 2026-12-12): the state of the three build steps, read from disk, so that it survives a restart of the program and one function
// feeds the Flow Navigator and the ribbon. For each of Synthesis, Implementation and Bitstream:
// - the last run of the step: the newest run folder (`runs/`) of the build flow that has the step's tool, with its exit code and time;
// - whether its output is up to date: the output file (build/<top>.json, .fasm, .bit) is compared with the files it is made from (the design
//   sources, the constraints file in use, similera.proj, and the previous step's output). A newer input makes it out of date.
// Memory files read by $readmemh are not looked at (a known limit, said in the tooltip).
use similera_core::flow::Step;
use similera_core::project::{Kind, Project};
use similera_core::runlog::RunSummary;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The three steps of the build, in flow order.
pub const STEPS: [Step; 3] = [Step::Synth, Step::Impl, Step::Bit];

/// The last run of one step: run folder id, the step's number in it, its result (None: still running or cut off), when it started, how long.
#[derive(Clone, Debug, PartialEq)]
pub struct LastRun { pub run: String, pub step_n: u32, pub ok: Option<bool>, pub started: String, pub secs: f32 }

/// Whether the step's output is up to date.
#[derive(Clone, Debug, PartialEq)]
pub enum Fresh { NotBuilt, UpToDate, Stale(String) }

#[derive(Clone, Debug, PartialEq)]
pub struct StepStat { pub step: Step, pub last: Option<LastRun>, pub fresh: Fresh, pub output: PathBuf, /** the build run before `last` that has this step (Compare Last Two) */ pub prev: Option<String> }

/// The tool name a step's log has in run.json.
pub fn tool_of(p: &Project, s: Step) -> String { match s { Step::Synth => "yosys".into(), Step::Impl => "nextpnr-himbaechel".into(), Step::Bit => similera_core::pack::bit_tool(p), _ => String::new() } }

/// The step's output file.
pub fn output_of(p: &Project, s: Step) -> PathBuf {
    match s { Step::Synth => p.dir.join("build").join(format!("{}.json", p.top)), Step::Impl => similera_core::pack::impl_file(p), _ => similera_core::pack::bit_file(p) }
}

/// The targets of build runs (`flow::Step::title` of the last step); other runs (simulation, lint, netlist simulation) also use yosys and
/// are left out.
fn is_build_target(t: &str) -> bool { t == Step::Synth.title() || t == Step::Impl.title() || t == Step::Bit.title() }

fn mtime(p: &Path) -> Option<SystemTime> { similera_core::fsx::metadata(p).and_then(|m| m.modified()).ok() }

/// The files the step's output is made from: name shown to the user, path.
fn inputs_of(p: &Project, s: Step) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = p.docs.iter().filter(|d| d.kind == Kind::Design).map(|d| (d.name.clone(), d.path.clone())).collect();
    v.push(("similera.proj".into(), p.dir.join("similera.proj")));
    if s != Step::Synth {
        let xdc = p.get("constraints").and_then(|c| p.docs.iter().find(|d| d.name == c)).or_else(|| p.docs.iter().find(|d| d.kind == Kind::Constraint));
        if let Some(d) = xdc { v.push((d.name.clone(), d.path.clone())); }
        let prev = if s == Step::Impl { Step::Synth } else { Step::Impl };
        let o = output_of(p, prev);
        v.push((format!("{} (the {} output)", o.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), name_of(prev)), o));
    }
    v
}

/// The step's name in a sentence.
pub fn name_of(s: Step) -> &'static str { match s { Step::Synth => "synthesis", Step::Impl => "implementation", Step::Bit => "bitstream", Step::Sim => "simulation", Step::Vwf => "waveform simulation" } }

/// The state of the three steps. `runs`: the project's run folders, newest first (`runlog::list_runs`).
pub fn status(p: &Project, runs: &[RunSummary]) -> [StepStat; 3] {
    STEPS.map(|s| {
        let tool = tool_of(p, s);
        let mut with = runs.iter().filter(|r| is_build_target(&r.target)).filter_map(|r| r.steps.iter().find(|x| x.tool == tool).map(|x| (r, x)));
        let last = with.next().map(|(r, x)| LastRun { run: r.id.clone(), step_n: x.n, ok: x.rc.map(|c| c == 0), started: r.started.clone(), secs: x.secs });
        let prev = with.next().map(|(r, _)| r.id.clone());
        let output = output_of(p, s);
        let fresh = match mtime(&output) {
            None => Fresh::NotBuilt,
            Some(out) => match inputs_of(p, s).into_iter().filter_map(|(n, f)| mtime(&f).filter(|t| *t > out).map(|t| (t, n))).max_by_key(|x| x.0) {
                Some((_, n)) => Fresh::Stale(n),
                None => Fresh::UpToDate,
            },
        };
        StepStat { step: s, last, fresh, output, prev }
    })
}

/// A4: how long the step usually takes in this project: the time of its last good run with the same top module. None before the first one.
pub fn usual_secs(p: &Project, runs: &[RunSummary], s: Step) -> Option<f32> {
    let tool = tool_of(p, s);
    if tool.is_empty() { return None; }
    runs.iter().filter(|r| is_build_target(&r.target) && r.top == p.top).filter_map(|r| r.steps.iter().find(|x| x.tool == tool && x.rc == Some(0))).map(|x| x.secs).next()
}
fn secs_text(s: f32) -> String { if s < 1.0 { "1 s".into() } else if s < 90.0 { format!("{s:.0} s") } else { format!("{:.1} min", s / 60.0) } }
/// "12 s of about 160 s"; without an estimate, or past it by more than a tenth, only the time so far.
pub fn clock_text(now: f32, est: Option<f32>) -> String {
    match est { Some(e) if now <= e.max(1.0) * 1.1 => format!("{now:.0} s of about {}", secs_text(e)), Some(e) => format!("{now:.0} s (last time {})", secs_text(e)), None => format!("{now:.0} s") }
}
/// The part of the step that is done, for the progress bar: never more than 95 % while the step runs; half without an estimate.
pub fn part_done(now: f32, est: Option<f32>) -> f32 { est.map_or(0.5, |e| (now / e.max(0.5)).clamp(0.02, 0.95)) }
pub fn estimate_tip(step: Option<f32>, rest: Option<f32>) -> String {
    match (step, rest) {
        (None, _) => "No estimate: this step has no earlier good run in this project's runs folder.".into(),
        (Some(s), r) => format!("The last good run of this step took {}.{} A changed design can take more or less time.", secs_text(s), match r { Some(r) if r > 0.0 => format!(" The steps after it took {}.", secs_text(r)), _ => String::new() }),
    }
}
/// The phase of the place and route that a line of nextpnr starts.
pub fn phase_of(tool: &str, line: &str) -> Option<&'static str> {
    if !tool.starts_with("nextpnr") { return None; }
    let t = line.trim_start_matches("Info: ").trim_start();
    if t.starts_with("Creating initial analytic placement") || t.starts_with("Running main analytical placer") { Some("placing") }
    else if t.starts_with("Routing global") || t.starts_with("Routing..") || t.starts_with("Running router") || t.starts_with("Setting up routing") { Some("routing") }
    else { None }
}

impl StepStat {
    /// The mark of the Flow Navigator when this session has not run the step: the last run's result, only while its output is up to date.
    pub fn nav_state(&self) -> Option<bool> { if self.fresh == Fresh::UpToDate { self.last.as_ref().and_then(|l| l.ok) } else { None } }
    /// Short label of the ribbon's status button.
    pub fn label(&self) -> &'static str {
        match (&self.fresh, self.last.as_ref().and_then(|l| l.ok)) {
            (_, Some(false)) => "Last run failed",
            (Fresh::NotBuilt, _) => "Not built yet",
            (Fresh::Stale(_), _) => "Out of date",
            (Fresh::UpToDate, _) => "Up to date",
        }
    }
    /// One line for tooltips: the last run and whether the output is up to date.
    pub fn line(&self) -> String {
        let run = match &self.last {
            Some(l) => format!("Last {} run: {} ({}, {:.0} s, run {}).", name_of(self.step), match l.ok { Some(true) => "ok", Some(false) => "failed", None => "did not finish" }, l.started.replace('T', " "), l.secs, l.run),
            None => format!("No {} run in this project's runs folder.", name_of(self.step)),
        };
        let out = self.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let fresh = match &self.fresh {
            Fresh::NotBuilt => format!("build/{out} does not exist."),
            Fresh::UpToDate => format!("build/{out} is newer than every file it is made from (memory files of $readmemh are not checked)."),
            Fresh::Stale(n) => format!("Out of date: {n} changed after build/{out} was written."),
        };
        format!("{run} {fresh}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use similera_core::runlog::StepSummary;

    fn run(id: &str, target: &str, steps: &[(&str, Option<i32>)]) -> RunSummary {
        RunSummary { id: id.into(), dir: PathBuf::new(), target: target.into(), top: "demo".into(), status: "ok".into(), started: format!("2026-12-12T{id}"), secs: 1.0,
            steps: steps.iter().enumerate().map(|(i, (t, rc))| StepSummary { n: i as u32 + 1, tool: t.to_string(), log: String::new(), rc: *rc, secs: 2.0, lines: 0, dropped: 0 }).collect(), verbosity: "normal".into() }
    }

    fn set_old(p: &Path, secs_ago: u64) {
        let f = similera_core::fsx::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - std::time::Duration::from_secs(secs_ago)).unwrap();
    }

    #[test]
    fn a4_the_usual_time_is_that_of_the_last_good_run() {
        let mut p = Project { name: "demo".into(), dir: PathBuf::new(), part: "xc7a100tcsg324-1".into(), top: "demo".into(), format: 1, extra: vec![], docs: vec![] };
        let t = Step::Impl.title();
        let mut runs = vec![run("4", t, &[("yosys", Some(0)), ("nextpnr-himbaechel", None)]), run("3", t, &[("yosys", Some(0)), ("nextpnr-himbaechel", Some(1))]), run("2", t, &[("yosys", Some(0)), ("nextpnr-himbaechel", Some(0))])];
        runs[1].steps[1].secs = 1.0; runs[2].steps[1].secs = 159.0;
        assert_eq!(usual_secs(&p, &runs, Step::Impl), Some(159.0), "the running and the failed run do not count");
        assert_eq!(usual_secs(&p, &runs, Step::Bit), None);
        p.top = "other".into(); assert_eq!(usual_secs(&p, &runs, Step::Impl), None);
        assert_eq!((clock_text(12.0, Some(159.0)), clock_text(12.0, None), clock_text(9.0, Some(4.0))), ("12 s of about 2.7 min".into(), "12 s".into(), "9 s (last time 4 s)".into()));
        assert_eq!((part_done(1000.0, Some(10.0)), part_done(5.0, Some(10.0)), part_done(5.0, None)), (0.95, 0.5, 0.5));
        assert_eq!((phase_of("nextpnr-himbaechel", "Info: Routing global clocks..."), phase_of("nextpnr-himbaechel", "Info: Creating initial analytic placement for 173 cells"), phase_of("yosys", "Routing..")), (Some("routing"), Some("placing"), None));
    }

    #[test]
    fn u3b_step_status_from_runs_and_file_times() {
        let d = std::env::temp_dir().join(format!("similera-stepstat-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        let p = Project::create(&d, "demo").unwrap();
        for d0 in &p.docs { set_old(&d0.path, 600); }
        set_old(&p.dir.join("similera.proj"), 600);
        // nothing built: no run, no output
        let s = status(&p, &[]);
        assert!(s.iter().all(|x| x.fresh == Fresh::NotBuilt && x.last.is_none()));
        assert_eq!(s[2].label(), "Not built yet");
        // a bitstream run: the newest build run gives each step its result; a simulation run (no yosys) and a netlist run are skipped
        similera_core::fsx::create_dir_all(p.dir.join("build")).unwrap();
        for s in STEPS { similera_core::fsx::write(output_of(&p, s), "x").unwrap(); }
        set_old(&output_of(&p, Step::Synth), 300); set_old(&output_of(&p, Step::Impl), 200); set_old(&output_of(&p, Step::Bit), 100);
        let runs = vec![run("120000", "Simulate Mapped Netlist", &[("yosys", Some(1))]), run("110000", "Generate Bitstream", &[("yosys", Some(0)), ("nextpnr-himbaechel", Some(0)), ("fpga-as", Some(0))])];
        let s = status(&p, &runs);
        assert!(s.iter().all(|x| x.fresh == Fresh::UpToDate), "{s:?}");
        assert_eq!((s[0].last.as_ref().unwrap().run.as_str(), s[0].prev.as_deref()), ("110000", None));
        assert_eq!((s[1].last.as_ref().unwrap().step_n, s[1].nav_state()), (2, Some(true)));
        assert_eq!(s[2].label(), "Up to date");
        // a design file saved after the outputs: every step is out of date and the navigator shows no mark from disk
        let v = p.docs.iter().find(|x| x.kind == Kind::Design).unwrap();
        similera_core::fsx::write(&v.path, "// edited\n").unwrap();
        let s = status(&p, &runs);
        assert!(s.iter().all(|x| x.fresh == Fresh::Stale(v.name.clone())), "{s:?}");
        assert!(s.iter().all(|x| x.nav_state().is_none()));
        assert!(s[2].line().contains(&format!("Out of date: {} changed", v.name)), "{}", s[2].line());
        // only the constraints file changed: synthesis stays up to date, implementation and the bitstream do not
        set_old(&v.path, 600);
        let x = p.docs.iter().find(|x| x.kind == Kind::Constraint).unwrap();
        similera_core::fsx::write(&x.path, "# pins\n").unwrap();
        let s = status(&p, &runs);
        assert_eq!(s[0].fresh, Fresh::UpToDate);
        assert_eq!(s[1].fresh, Fresh::Stale(x.name.clone()));
        // a newer implementation than the bitstream makes the bitstream out of date through the chain
        set_old(&x.path, 600);
        set_old(&output_of(&p, Step::Impl), 50);
        let s = status(&p, &runs);
        assert_eq!(s[1].fresh, Fresh::UpToDate);
        assert!(matches!(&s[2].fresh, Fresh::Stale(n) if n.starts_with("demo.fasm")), "{:?}", s[2].fresh);
        // a failed last run
        let s = status(&p, &[run("130000", "Run Synthesis", &[("yosys", Some(1))])]);
        assert_eq!((s[0].label(), s[0].nav_state()), ("Last run failed", Some(false)));
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// Phase 4: a Tang Nano project has other file and tool names; the state of its steps is read from those.
    #[test]
    fn step_status_of_a_tang_nano_project() {
        let d = std::env::temp_dir().join(format!("similera-stepstat-tang-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        let mut s = similera_core::newproject::NewSpec::new(d.join("t"), "t");
        s.board = "tang_nano_9k".into(); s.starter = similera_core::newproject::Starter::Example("led6".into());
        let p = similera_core::newproject::create(&s).unwrap().project;
        let names: Vec<String> = STEPS.iter().map(|s| output_of(&p, *s).file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["t.json", "t_routed.json", "t.fs"]);
        for x in &p.docs { set_old(&x.path, 600); }
        set_old(&p.dir.join("similera.proj"), 600);
        similera_core::fsx::create_dir_all(p.dir.join("build")).unwrap();
        for s in STEPS { similera_core::fsx::write(output_of(&p, s), "x").unwrap(); }
        set_old(&output_of(&p, Step::Synth), 300); set_old(&output_of(&p, Step::Impl), 200);
        let st = status(&p, &[run("110000", "Generate Bitstream", &[("yosys", Some(0)), ("nextpnr-himbaechel", Some(0)), ("gowin_pack", Some(0))])]);
        assert!(st.iter().all(|x| x.nav_state() == Some(true)), "{st:?}");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }
}

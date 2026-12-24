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
pub fn tool_of(s: Step) -> &'static str { match s { Step::Synth => "yosys", Step::Impl => "nextpnr-himbaechel", Step::Bit => "fpga-as", _ => "" } }

/// The step's output file.
pub fn output_of(p: &Project, s: Step) -> PathBuf {
    let ext = match s { Step::Synth => "json", Step::Impl => "fasm", _ => "bit" };
    p.dir.join("build").join(format!("{}.{ext}", p.top))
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
        let mut with = runs.iter().filter(|r| is_build_target(&r.target)).filter_map(|r| r.steps.iter().find(|x| x.tool == tool_of(s)).map(|x| (r, x)));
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
}

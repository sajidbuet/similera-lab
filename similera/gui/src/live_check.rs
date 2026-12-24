// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-06 (report 64, row E1): syntax and lint checking while typing. After a pause in typing the lint runs on a copy that holds the editor's
// unsaved text (similera_core::lint::run_live: the project folder is never written, nothing is saved); its findings are drawn in the editor as
// wavy underlines with a gutter mark and a tooltip, and counted in the status bar. They do not go to the Messages panel: that panel keeps the
// findings of Check Design (Lint) and of the flow. One check runs at a time; typing during a check starts another one after the next pause.
// Measured on this PC (MINI-CPU, 9 design files): one lint run takes 192-208 ms (20 runs), so a pause of 700 ms is the main delay.
use similera_core::lint::LiveJob;
use similera_core::messages::{Msg, Sev};
use std::time::Duration; use web_time::Instant;

/// The pause in typing after which the check starts.
pub const PAUSE_MS: u64 = 700;

/// A finding at a line of a file of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark { pub file: String, pub line: usize, pub sev: Sev, pub id: String, pub text: String }

/// What the frame loop should do now.
#[derive(Debug, PartialEq)]
pub enum Tick { Idle, Start, Wait(Duration) }

#[derive(Default)]
pub struct LiveCheck {
    job: Option<LiveJob>,
    /// when the pause ends (set by every change of the text)
    pub due: Option<Instant>,
    pub marks: Vec<Mark>,
    /// findings of severity Error without a line (for example "Design elaboration failed")
    pub unplaced_errors: usize,
    pub secs: f32,
    /// why the last check could not run
    pub err: Option<String>,
    pub runs: u32,
}

/// The findings with a file and a line (Info rows are left out).
pub fn marks_of(msgs: &[Msg]) -> Vec<Mark> {
    msgs.iter().filter(|m| m.sev != Sev::Info).filter_map(|m| m.loc.as_ref().map(|(f, l)| Mark { file: f.clone(), line: *l, sev: m.sev, id: m.id.clone(), text: m.text.clone() })).collect()
}

impl LiveCheck {
    /// The text changed: the check starts after the pause.
    pub fn touch(&mut self, now: Instant) { self.due = Some(now + Duration::from_millis(PAUSE_MS)); }

    /// Another project, or the check was turned off: nothing is shown and nothing is pending (a running check is dropped; its result is lost).
    pub fn clear(&mut self) { self.job = None; self.due = None; self.marks.clear(); self.unplaced_errors = 0; self.err = None; }

    pub fn running(&self) -> bool { self.job.is_some() }

    /// Takes a finished result, then says whether a check should start now (the pause is over and none runs) or when to look again.
    pub fn tick(&mut self, now: Instant, enabled: bool) -> Tick {
        if let Some(j) = &self.job {
            match j.rx.try_recv() {
                Ok(r) => { self.job = None; self.apply(r); }
                Err(std::sync::mpsc::TryRecvError::Empty) => return Tick::Wait(Duration::from_millis(50)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.job = None; self.err = Some("the check stopped without a result".into()); }
            }
        }
        if !enabled { if self.due.is_some() || !self.marks.is_empty() { self.clear(); } return Tick::Idle; }
        match self.due {
            None => Tick::Idle,
            Some(d) if now >= d => { self.due = None; Tick::Start }
            Some(d) => Tick::Wait(d - now),
        }
    }

    pub fn begin(&mut self, job: LiveJob) { self.job = Some(job); self.runs += 1; }

    pub fn apply(&mut self, r: Result<(Vec<Msg>, f32), String>) {
        match r {
            Ok((m, s)) => { self.err = None; self.secs = s; self.marks = marks_of(&m); self.unplaced_errors = m.iter().filter(|x| x.loc.is_none() && x.sev == Sev::Error).count(); }
            Err(e) => { self.err = Some(e); self.marks.clear(); self.unplaced_errors = 0; }
        }
    }

    /// (errors, warnings) with a line; Important counts as a warning.
    pub fn counts(&self) -> (usize, usize) {
        (self.marks.iter().filter(|m| m.sev == Sev::Error).count(), self.marks.iter().filter(|m| m.sev != Sev::Error).count())
    }

    /// The status bar text and whether it is an error (red), a warning (amber) or quiet.
    pub fn summary(&self) -> (String, Option<Sev>) {
        if let Some(e) = &self.err { return (format!("Live check: not run ({e})"), Some(Sev::Warning)); }
        if self.runs == 0 { return ("Live check: waiting".into(), None); }
        let (e, w) = self.counts();
        let e = if e == 0 { self.unplaced_errors } else { e };
        let busy = if self.running() || self.due.is_some() { " ..." } else { "" };
        let t = match (e, w) {
            (0, 0) => format!("Live check: no problems{busy}"),
            _ => format!("Live check: {e} error{}, {w} warning{}{busy}", if e == 1 { "" } else { "s" }, if w == 1 { "" } else { "s" }),
        };
        (t, if e > 0 { Some(Sev::Error) } else if w > 0 { Some(Sev::Warning) } else { None })
    }

    /// The findings of one line of one file, most severe first.
    pub fn at(&self, file: &str, line: usize) -> Vec<&Mark> {
        let mut v: Vec<&Mark> = self.marks.iter().filter(|m| m.file == file && m.line == line).collect();
        v.sort_by_key(|m| m.sev.rank());
        v
    }

    /// For the scripted checks: `live=runs:errors:warnings:file@line,...`
    pub fn state(&self) -> String {
        let (e, w) = self.counts();
        let at: Vec<String> = self.marks.iter().map(|m| format!("{}@{}", m.file, m.line)).collect();
        format!("live={}:{}:{}:{}{}", self.runs, e, w, if at.is_empty() { "-".to_string() } else { at.join(",") }, if self.running() || self.due.is_some() { ":busy" } else { "" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(sev: Sev, loc: Option<(&str, usize)>, text: &str) -> Msg {
        let mut m = Msg::generic(sev, "lint", text.into(), "00:00:00", loc.map(|(f, l)| (f.to_string(), l)), None);
        m.id = "LNT-007".into();
        m
    }

    #[test]
    fn starts_only_after_the_pause_and_typing_moves_the_pause() {
        let mut c = LiveCheck::default();
        let t0 = Instant::now();
        assert_eq!(c.tick(t0, true), Tick::Idle, "nothing typed: nothing to do");
        c.touch(t0);
        assert!(matches!(c.tick(t0 + Duration::from_millis(300), true), Tick::Wait(_)));
        c.touch(t0 + Duration::from_millis(400));
        assert!(matches!(c.tick(t0 + Duration::from_millis(800), true), Tick::Wait(_)), "a key 400 ms later moves the start");
        assert_eq!(c.tick(t0 + Duration::from_millis(1100), true), Tick::Start);
        assert_eq!(c.tick(t0 + Duration::from_millis(1200), true), Tick::Idle, "started once");
        c.touch(t0);
        assert_eq!(c.tick(t0 + Duration::from_secs(5), false), Tick::Idle, "turned off: never starts");
        assert!(c.due.is_none());
    }

    #[test]
    fn findings_become_marks_and_a_summary() {
        let mut c = LiveCheck::default();
        let (tx, rx) = std::sync::mpsc::channel();
        c.begin(LiveJob { rx });
        assert!(matches!(c.tick(Instant::now(), true), Tick::Wait(_)), "running");
        tx.send(Ok((vec![msg(Sev::Error, Some(("a.sv", 4)), "expected ';'"), msg(Sev::Warning, Some(("a.sv", 9)), "w"), msg(Sev::Important, Some(("b.sv", 2)), "i"),
            msg(Sev::Error, None, "Design elaboration failed"), msg(Sev::Info, Some(("a.sv", 1)), "info")], 0.2))).unwrap();
        assert_eq!(c.tick(Instant::now(), true), Tick::Idle);
        assert_eq!(c.counts(), (1, 2));
        assert_eq!(c.at("a.sv", 4)[0].text, "expected ';'");
        assert!(c.at("a.sv", 1).is_empty(), "Info rows are not drawn");
        assert_eq!(c.summary(), ("Live check: 1 error, 2 warnings".into(), Some(Sev::Error)));
        assert_eq!(c.state(), "live=1:1:2:a.sv@4,a.sv@9,b.sv@2");
        // only an error without a line: still counted
        c.apply(Ok((vec![msg(Sev::Error, None, "Design elaboration failed")], 0.2)));
        assert_eq!(c.summary().0, "Live check: 1 error, 0 warnings");
        c.apply(Ok((vec![], 0.2)));
        assert_eq!(c.summary(), ("Live check: no problems".into(), None));
        c.apply(Err("the project has no top module".into()));
        assert!(c.summary().0.contains("not run") && c.marks.is_empty());
        // off: marks go away
        c.apply(Ok((vec![msg(Sev::Warning, Some(("a.sv", 9)), "w")], 0.2)));
        assert_eq!(c.tick(Instant::now(), false), Tick::Idle);
        assert!(c.marks.is_empty());
    }
}

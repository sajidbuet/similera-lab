// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The policy around the lint action (GS-4) kept apart from the window code so that it can be tested headlessly: which steps a click runs, when lint goes
// first (only when "Run lint automatically before synthesis" is on and the run includes synthesis), and what happens to a finished lint run. Lint is advisory:
// its findings go to the Messages panel and NEVER block the flow; a lint failure posts a Warning (an Error for a manual run) and the flow continues.
use similera_core::flow::{Sev, Step};
use similera_core::lint::{self, LintJob, LintResult};
use similera_core::messages::Msg;

/// The steps a click on `target` runs: the steps it implies whose results are not valid yet (`state` = Some(true) for a valid result).
pub fn plan_steps(target: Step, state: &[Option<bool>; 5]) -> Vec<Step> {
    let mut steps = vec![];
    match target {
        Step::Sim | Step::Vwf | Step::Synth => steps.push(target),
        Step::Impl => { if state[1] != Some(true) { steps.push(Step::Synth); } steps.push(Step::Impl); }
        Step::Bit => { if state[1] != Some(true) { steps.push(Step::Synth); } if state[2] != Some(true) { steps.push(Step::Impl); } steps.push(Step::Bit); }
    }
    steps
}

/// Lint goes first only when the author turned it on and the run includes synthesis (Run Synthesis, or Run Implementation / Generate Bitstream when
/// they imply it).
pub fn lint_first(auto: bool, steps: &[Step]) -> bool { auto && steps.contains(&Step::Synth) }

/// The result of a lint job if it has finished (a stopped lint thread counts as a failure).
pub fn try_take(job: &LintJob) -> Option<Result<LintResult, String>> {
    match job.rx.try_recv() {
        Ok(r) => Some(r),
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err("the lint thread stopped without a result".into())),
    }
}

/// What the shell does after a lint run.
pub struct Done {
    /// messages for the status list: (severity, text)
    pub notes: Vec<(Sev, String)>,
    /// a short toast
    pub toast: Option<(Sev, String)>,
    /// the flow run that was waiting for the lint (never blocked by it), unless the author stopped it
    pub continue_with: Option<Step>,
}

/// Applies a finished lint run: the findings replace the earlier lint rows of the Messages list; the waiting flow run (`pending`) always continues, except
/// when the author pressed Stop (`cancelled`).
pub fn finish(msgs: &mut Vec<Msg>, res: Result<LintResult, String>, pending: Option<Step>, cancelled: bool) -> Done {
    let mut d = Done { notes: vec![], toast: None, continue_with: if cancelled { None } else { pending } };
    match res {
        Ok(r) => {
            let n = lint::replace_in(msgs, &r);
            let (e, _, _) = r.counts();
            if cancelled { d.notes.push((Sev::Warning, "Lint was stopped".into())); }
            else if pending.is_some() && r.exit != 0 { d.notes.push((Sev::Warning, format!("Lint reported {e} error(s); its findings are advisory, the flow continues"))); d.toast = Some((Sev::Warning, format!("Lint: {n} finding(s); the flow continues"))); }
            else { d.toast = Some((Sev::Info, format!("Lint finished: {n} finding(s)"))); }
        }
        Err(e) => {
            if cancelled { d.notes.push((Sev::Warning, "Lint was stopped".into())); }
            else if pending.is_some() { d.notes.push((Sev::Warning, format!("Lint could not run ({e}); the flow continues"))); }
            else { d.notes.push((Sev::Error, format!("Lint could not run: {e}"))); }
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use similera_core::messages::Sev as MSev;

    #[test]
    fn a_click_runs_the_steps_it_implies() {
        let fresh = [None; 5];
        assert_eq!(plan_steps(Step::Sim, &fresh), vec![Step::Sim]);
        assert_eq!(plan_steps(Step::Synth, &fresh), vec![Step::Synth]);
        assert_eq!(plan_steps(Step::Impl, &fresh), vec![Step::Synth, Step::Impl]);
        assert_eq!(plan_steps(Step::Bit, &fresh), vec![Step::Synth, Step::Impl, Step::Bit]);
        let synth_ok = [None, Some(true), None, None, None];
        assert_eq!(plan_steps(Step::Impl, &synth_ok), vec![Step::Impl]);
        assert_eq!(plan_steps(Step::Bit, &synth_ok), vec![Step::Impl, Step::Bit]);
    }

    #[test]
    fn lint_goes_first_only_when_on_and_synthesis_is_in_the_run() {
        let fresh = [None; 5];
        assert!(!lint_first(false, &plan_steps(Step::Synth, &fresh)), "off by default: never");
        assert!(lint_first(true, &plan_steps(Step::Synth, &fresh)));
        assert!(lint_first(true, &plan_steps(Step::Impl, &fresh)), "Run Implementation implies synthesis");
        assert!(lint_first(true, &plan_steps(Step::Bit, &fresh)));
        assert!(!lint_first(true, &plan_steps(Step::Impl, &[None, Some(true), None, None, None])), "synthesis is already valid: no lint");
        assert!(!lint_first(true, &plan_steps(Step::Sim, &fresh)) && !lint_first(true, &plan_steps(Step::Vwf, &fresh)), "simulation does not synthesise");
    }

    fn err_finding() -> Msg { Msg::generic(MSev::Error, "lint", "boom".into(), "00:00:00", None, None) }

    #[test]
    fn findings_never_block_the_waiting_flow_run() {
        let mut msgs = vec![Msg::generic(MSev::Info, "flow", "x".into(), "00:00:00", None, None)];
        // a lint run with an Error finding: the flow still continues, with a warning that says so
        let r = LintResult { msgs: vec![err_finding()], exit: 1, ..Default::default() };
        let d = finish(&mut msgs, Ok(r), Some(Step::Synth), false);
        assert_eq!(d.continue_with, Some(Step::Synth));
        assert!(d.notes.iter().any(|(s, t)| *s == Sev::Warning && t.contains("advisory")), "{:?}", d.notes.iter().map(|n| &n.1).collect::<Vec<_>>());
        assert!(msgs.iter().any(|m| m.text == "boom") && msgs.iter().any(|m| m.tool == "flow"), "findings added, flow messages kept");
        // a second run replaces the findings of the first
        let again = LintResult { msgs: vec![], exit: 0, ..Default::default() };
        let _ = finish(&mut msgs, Ok(again), None, false);
        assert!(!msgs.iter().any(|m| m.text == "boom"));
    }

    #[test]
    fn a_lint_failure_warns_and_the_flow_continues_a_manual_failure_is_an_error() {
        let mut msgs = vec![];
        let d = finish(&mut msgs, Err("yosys did not start".into()), Some(Step::Impl), false);
        assert_eq!(d.continue_with, Some(Step::Impl));
        assert!(d.notes.len() == 1 && d.notes[0].0 == Sev::Warning && d.notes[0].1.contains("the flow continues"));
        let d = finish(&mut msgs, Err("yosys did not start".into()), None, false);
        assert!(d.continue_with.is_none() && d.notes[0].0 == Sev::Error);
    }

    #[test]
    fn stop_ends_the_waiting_run_too() {
        let mut msgs = vec![];
        let d = finish(&mut msgs, Err("cancelled".into()), Some(Step::Synth), true);
        assert!(d.continue_with.is_none(), "the author stopped it: the flow does not start");
        let d = finish(&mut msgs, Ok(LintResult::default()), Some(Step::Synth), true);
        assert!(d.continue_with.is_none());
    }

    #[test]
    fn a_finished_or_vanished_job_is_noticed() {
        use std::sync::{atomic::AtomicBool, mpsc, Arc};
        let (tx, rx) = mpsc::channel();
        let job = LintJob { rx, cancel: Arc::new(AtomicBool::new(false)) };
        assert!(try_take(&job).is_none(), "nothing yet");
        tx.send(Ok(LintResult::default())).unwrap();
        assert!(matches!(try_take(&job), Some(Ok(_))));
        drop(tx);
        assert!(matches!(try_take(&job), Some(Err(_))), "a dropped sender is a failure, not a hang");
    }
}

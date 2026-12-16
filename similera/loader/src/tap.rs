// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! IEEE 1149.1 TAP controller (the 16-state diagram of AMD UG470 v1.17 Figure 10-2) and shortest TMS paths.
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    TestLogicReset, RunTestIdle,
    SelectDr, CaptureDr, ShiftDr, Exit1Dr, PauseDr, Exit2Dr, UpdateDr,
    SelectIr, CaptureIr, ShiftIr, Exit1Ir, PauseIr, Exit2Ir, UpdateIr,
}

pub const ALL: [Tap; 16] = [
    Tap::TestLogicReset, Tap::RunTestIdle, Tap::SelectDr, Tap::CaptureDr, Tap::ShiftDr, Tap::Exit1Dr, Tap::PauseDr, Tap::Exit2Dr, Tap::UpdateDr,
    Tap::SelectIr, Tap::CaptureIr, Tap::ShiftIr, Tap::Exit1Ir, Tap::PauseIr, Tap::Exit2Ir, Tap::UpdateIr,
];

/// State after one TCK with `tms`.
pub fn next(s: Tap, tms: bool) -> Tap {
    use Tap::*;
    match (s, tms) {
        (TestLogicReset, false) => RunTestIdle, (TestLogicReset, true) => TestLogicReset,
        (RunTestIdle, false) => RunTestIdle, (RunTestIdle, true) => SelectDr,
        (SelectDr, false) => CaptureDr, (SelectDr, true) => SelectIr,
        (CaptureDr, false) => ShiftDr, (CaptureDr, true) => Exit1Dr,
        (ShiftDr, false) => ShiftDr, (ShiftDr, true) => Exit1Dr,
        (Exit1Dr, false) => PauseDr, (Exit1Dr, true) => UpdateDr,
        (PauseDr, false) => PauseDr, (PauseDr, true) => Exit2Dr,
        (Exit2Dr, false) => ShiftDr, (Exit2Dr, true) => UpdateDr,
        (UpdateDr, false) => RunTestIdle, (UpdateDr, true) => SelectDr,
        (SelectIr, false) => CaptureIr, (SelectIr, true) => TestLogicReset,
        (CaptureIr, false) => ShiftIr, (CaptureIr, true) => Exit1Ir,
        (ShiftIr, false) => ShiftIr, (ShiftIr, true) => Exit1Ir,
        (Exit1Ir, false) => PauseIr, (Exit1Ir, true) => UpdateIr,
        (PauseIr, false) => PauseIr, (PauseIr, true) => Exit2Ir,
        (Exit2Ir, false) => ShiftIr, (Exit2Ir, true) => UpdateIr,
        (UpdateIr, false) => RunTestIdle, (UpdateIr, true) => SelectDr,
    }
}

/// Shortest TMS sequence (first clock first) from `from` to `to`; empty when equal. Ties prefer TMS=0 first, so the result is deterministic.
pub fn path(from: Tap, to: Tap) -> Vec<bool> {
    if from == to { return vec![]; }
    let mut prev: Vec<Option<(usize, bool)>> = vec![None; 16];
    let idx = |s: Tap| ALL.iter().position(|x| *x == s).unwrap();
    let mut seen = [false; 16];
    let mut q = VecDeque::new();
    seen[idx(from)] = true;
    q.push_back(from);
    while let Some(s) = q.pop_front() {
        for tms in [false, true] {
            let n = next(s, tms);
            if !seen[idx(n)] { seen[idx(n)] = true; prev[idx(n)] = Some((idx(s), tms)); if n == to { q.clear(); break; } q.push_back(n); }
        }
    }
    let mut v = Vec::new();
    let mut cur = idx(to);
    while let Some((p, tms)) = prev[cur] { v.push(tms); cur = p; }
    v.reverse();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(mut s: Tap, p: &[bool]) -> Tap { for t in p { s = next(s, *t); } s }

    #[test]
    fn every_pair_is_reached_by_its_path() {
        for a in ALL { for b in ALL { assert_eq!(walk(a, &path(a, b)), b, "{a:?} -> {b:?}"); assert!(path(a, b).len() <= 8, "{a:?} -> {b:?}"); } }
    }

    #[test]
    fn known_paths_of_ug470_table_10_4() {
        // steps 2-4: RTI -> SELECT-IR -> SHIFT-IR is TMS 1,1,0,0 (the table's "1 clock TMS=0 .. 2 clocks TMS=1, 2 clocks TMS=0" starts from TLR)
        assert_eq!(path(Tap::RunTestIdle, Tap::ShiftIr), vec![true, true, false, false]);
        assert_eq!(path(Tap::RunTestIdle, Tap::ShiftDr), vec![true, false, false]); // steps 13-14
        assert_eq!(path(Tap::TestLogicReset, Tap::RunTestIdle), vec![false]); // step 2
        assert_eq!(path(Tap::TestLogicReset, Tap::ShiftIr), vec![false, true, true, false, false]); // steps 2-4
        assert_eq!(path(Tap::Exit1Ir, Tap::RunTestIdle), vec![true, false]); // UPDATE-IR then RTI
        assert_eq!(path(Tap::Exit1Dr, Tap::RunTestIdle), vec![true, false]); // steps 17-18
        assert_eq!(path(Tap::RunTestIdle, Tap::SelectDr), vec![true]);
    }

    #[test]
    fn five_ones_reset_from_anywhere() {
        for a in ALL { assert_eq!(walk(a, &[true; 5]), Tap::TestLogicReset, "{a:?}"); }
    }
}

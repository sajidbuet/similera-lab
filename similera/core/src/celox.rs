// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! Celox for the desktop's live board runs (phase 9h): the program `similera-celox.exe` (`similera/celoxsim`), which takes the place of `vvp` when the design
//! is in its checked set. It uses the files of any other live run (the testbench, the control file, the VCD, the VGA pictures); `boardsim::run` starts it
//! and lets Icarus do the run when it refuses. SIMILERA Web has the same engine in its Worker (`webclient`).
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use crate::fsx::PathExt as _;

pub const EXE: &str = "similera-celox.exe";
/// Exit code: the design is not for this engine; the reason is on the line that starts with `OFF`.
pub const REFUSED: i32 = 3;
const OFF: &str = "SIMILERA celox off: ";
/// Files in the build folder: the request, and the line `on|<ms>` when the run has started.
const REQUEST: &str = "board_celox.json";
const STARTED: &str = "board_celox.txt";

/// Which simulator does the live run going on (or did the last one).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State { /** not asked for */ #[default] None, /** asked; the file it writes when it starts */ Asked(PathBuf), On, /** Icarus does it, for this reason */ Off(String) }
static STATE: Mutex<State> = Mutex::new(State::None);
fn set(s: State) { *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s; }
pub fn state() -> State {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let State::Asked(f) = &*s { if crate::fsx::read_to_string(f).is_ok_and(|t| t.starts_with("on|")) { *s = State::On; } }
    s.clone()
}

/// The program: `SIMILERA_CELOX` (for development), the tool bundle's `celox` folder, or beside this program.
pub fn find(bundle: &Path) -> Option<PathBuf> {
    let env = std::env::var_os("SIMILERA_CELOX").filter(|v| !v.is_empty()).map(PathBuf::from);
    let own = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(EXE)));
    env.into_iter().chain([bundle.join("celox").join(EXE)]).chain(own).find(|p| p.fs_is_file())
}

/// One live run for the program: the arguments for it. `log`: Icarus' messages of the compile; `cap`: the size limit of the VCD in bytes, before which
/// the program writes the file anew from the time reached (the run goes on).
pub fn request(build: &Path, dir: &Path, tb: &Path, vvp: &Path, designs: &[PathBuf], define: &str, log: &str, cap: u64) -> Result<Vec<String>, String> {
    let (req, on) = (build.join(REQUEST), build.join(STARTED)); let s = |p: &Path| crate::exec::fwd(p);
    let _ = crate::fsx::remove_file(&on);
    let v = serde_json::json!({ "tb": s(tb), "vvp": s(vvp), "dir": s(dir), "files": designs.iter().map(|d| s(d)).collect::<Vec<_>>(), "defines": [define], "log": log, "state": s(&on), "cap": cap });
    crate::fsx::write(&req, v.to_string()).map_err(|e| format!("cannot write {}: {e}", req.display()))?;
    set(State::Asked(on)); Ok(vec![s(&req)])
}
/// The reason in the program's output when it did not take the design.
pub fn refusal<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    lines.filter_map(|l| l.trim_end().strip_prefix(OFF)).last().unwrap_or("the program did not say why").to_string()
}
pub fn off(why: &str) { set(State::Off(why.to_string())); }
pub fn unused() { set(State::None); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_request_names_the_files_and_the_answer_is_read() {
        let d = std::env::temp_dir().join(format!("similera_celox_{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let a = request(&d, &d, &d.join("board_tb.v"), &d.join("board.vvp"), &[d.join("a \"b.v")], "X", "warning: \"y\"\n", 1 << 20).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
        assert!(v["files"][0].as_str().unwrap().ends_with("/a \"b.v") && v["log"] == "warning: \"y\"\n" && v["defines"][0] == "X" && v["cap"] == 1 << 20);
        assert_eq!(state(), State::Asked(d.join(STARTED)));
        std::fs::write(d.join(STARTED), "on|12").unwrap(); assert_eq!(state(), State::On);
        off("a latch"); assert_eq!(state(), State::Off("a latch".into())); unused(); assert_eq!(state(), State::None);
        assert_eq!(refusal(["x", "SIMILERA celox off: an inout port\r"].into_iter()), "an inout port");
        let _ = std::fs::remove_dir_all(&d);
    }
}

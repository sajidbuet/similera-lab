// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Error log S11: the editor notices source files changed on disk by another program (an instructor's copy, another editor). The size and the
// modification time of each open file are read every 2 s and when the window gets the focus back; a file whose stamp changed is read and
// compared with the editor's copy: unchanged buffers are reloaded, a buffer with unsaved edits asks "Reload from disk" or "Keep mine".
// No file-system notification library is used (no new dependency); a stamp check costs one metadata call per open file.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime}; use web_time::Instant;

/// How often the stamps are read while the window has the focus.
pub const PERIOD: Duration = Duration::from_secs(2);

/// What to do with a document whose file changed on disk.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Decision {
    /// the file holds what the editor last saved or read (our own save, or a touch without a change): nothing to do
    Same,
    /// the editor already holds the new text (typed the same change): only the saved copy is updated
    Adopt,
    /// no unsaved edits in the editor: take the file's text
    Reload,
    /// unsaved edits and a different file: ask the user
    Ask,
}

/// `text`: the editor's buffer; `saved`: the text last read from or written to the file; `disk`: the file now.
pub fn decide(text: &str, saved: &str, disk: &str) -> Decision {
    if disk == saved { Decision::Same } else if text == disk { Decision::Adopt } else if text == saved { Decision::Reload } else { Decision::Ask }
}

type Stamp = (Option<SystemTime>, u64);

#[derive(Default)]
pub struct DiskWatch {
    stamps: HashMap<PathBuf, Stamp>,
    last: Option<Instant>,
    focused: bool,
    /// files whose change waits for the user's answer (the first one is asked)
    pub ask: Vec<PathBuf>,
}

impl DiskWatch {
    /// True when the stamps should be read now: every `PERIOD` while focused, and at once when the window gets the focus back.
    pub fn due(&mut self, now: Instant, focused: bool) -> bool {
        let regained = focused && !self.focused;
        self.focused = focused;
        let elapsed = self.last.map_or(true, |t| now.duration_since(t) >= PERIOD);
        if regained || (focused && elapsed) { self.last = Some(now); true } else { false }
    }

    /// True when the file's stamp differs from the one seen last. The first look only records it; a file that cannot be read is skipped.
    pub fn changed(&mut self, path: &Path) -> bool {
        let Ok(m) = similera_core::fsx::metadata(path) else { return false };
        let st: Stamp = (m.modified().ok(), m.len());
        match self.stamps.insert(path.to_path_buf(), st) { None => false, Some(old) => old != st }
    }

    /// Records the current stamp without reporting a change (after a reload or a save made here).
    pub fn note(&mut self, path: &Path) { let _ = self.changed(path); }

    /// Another project was opened: start again.
    pub fn forget_all(&mut self) { self.stamps.clear(); self.ask.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_follows_the_buffer_state() {
        assert_eq!(decide("a", "a", "a"), Decision::Same, "own save or a touch");
        assert_eq!(decide("a+", "a", "a"), Decision::Same, "unsaved edits, file unchanged");
        assert_eq!(decide("a", "a", "b"), Decision::Reload, "no unsaved edits: reload");
        assert_eq!(decide("b", "a", "b"), Decision::Adopt, "the buffer already holds the new text");
        assert_eq!(decide("a+", "a", "b"), Decision::Ask, "unsaved edits and another text: ask");
        assert_eq!(decide("x\r\n", "x\r\n", "x\n"), Decision::Reload, "line endings are text too");
    }

    #[test]
    fn stamps_report_a_change_once() {
        let d = std::env::temp_dir().join(format!("similera-diskwatch-{}", std::process::id()));
        let _ = similera_core::fsx::create_dir_all(&d);
        let f = d.join("a.v");
        similera_core::fsx::write(&f, "module a; endmodule\n").unwrap();
        let mut w = DiskWatch::default();
        assert!(!w.changed(&f), "the first look only records");
        assert!(!w.changed(&f), "unchanged");
        similera_core::fsx::write(&f, "module a; wire x; endmodule\n").unwrap(); // another length: a change even when the clock is coarse
        assert!(w.changed(&f));
        assert!(!w.changed(&f), "reported once");
        assert!(!w.changed(&d.join("missing.v")), "a missing file is skipped");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn due_every_period_and_on_focus() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        assert!(w.due(t0, true), "first frame");
        assert!(!w.due(t0 + Duration::from_millis(500), true));
        assert!(w.due(t0 + PERIOD, true), "after the period");
        assert!(!w.due(t0 + PERIOD * 3, false), "not while another program has the focus");
        assert!(w.due(t0 + PERIOD * 3 + Duration::from_millis(10), true), "at once when the focus comes back");
    }
}

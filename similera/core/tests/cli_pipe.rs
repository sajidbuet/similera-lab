// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// OQ-43: every similera-cli command ends quietly when the reader of its output goes away (a closed pipe), instead of a Rust panic (exit 101).
use similera_core::cli::{is_closed_pipe_panic, BROKEN_PIPE_EXIT};
use std::process::{Command, Stdio};

/// Spawns the CLI with stdout piped and closes our end at once, so the child's first `println!` hits a closed pipe.
fn run_closed(args: &[&str]) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_similera-cli"))
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn similera-cli");
    drop(child.stdout.take()); // the reader goes away
    let out = child.wait_with_output().expect("wait");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).to_string())
}

#[test]
fn panic_text_classifier() {
    assert!(is_closed_pipe_panic("failed printing to stdout: The pipe is being closed. (os error 232)"));
    assert!(is_closed_pipe_panic("failed printing to stderr: Broken pipe (os error 32)"));
    assert!(!is_closed_pipe_panic("index out of bounds: the len is 3 but the index is 5"));
    assert!(!is_closed_pipe_panic(""));
}

#[test]
fn commands_end_quietly_on_a_closed_pipe() {
    let tmp = std::env::temp_dir().join(format!("similera-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let tmp_s = tmp.to_string_lossy().to_string();
    let mut cases: Vec<Vec<String>> = vec![
        vec!["explain".into(), "--list".into()],
        vec!["packs".into(), "list".into()],
        vec!["data".into(), "list".into()],
        vec!["runs".into(), "list".into(), "--project".into(), tmp_s.clone()],
        vec!["messages".into()],
        vec!["unknown-command".into()],
    ];
    if let Ok(b) = std::env::var("SIMILERA_BUNDLE") { cases.push(vec!["doctor".into(), "--json".into(), "--no-board".into(), "--bundle".into(), b]); }
    let mut quiet_exits = 0;
    for case in &cases {
        let args: Vec<&str> = case.iter().map(|s| s.as_str()).collect();
        for _ in 0..3 {
            let (code, err) = run_closed(&args);
            assert!(!err.contains("panicked"), "{args:?} panicked on a closed pipe: {err}");
            assert_ne!(code, 101, "{args:?} exited with the Rust panic code");
            if code == BROKEN_PIPE_EXIT { quiet_exits += 1; }
        }
    }
    // the guard really engaged for at least some commands (a command that printed nothing before the pipe closed has no reason to)
    assert!(quiet_exits > 0, "no command reported the closed pipe (exit {BROKEN_PIPE_EXIT}): is the guard installed?");
    let _ = std::fs::remove_dir_all(&tmp);
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance GB-N1 (1, 2): the stored Hazard3 Yosys log through the run-folder writer; index; search; cap.
use similera_core::runlog::{LogReader, StepLog, DEFAULT_CAP};
use std::io::BufRead;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("similera-h3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn fixture() -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("hazard3-synth.log") }

fn feed(log: &StepLog, path: &std::path::Path) -> u32 {
    let mut br = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut buf = vec![];
    let mut n = 0;
    loop { buf.clear(); if br.read_until(b'\n', &mut buf).unwrap() == 0 { break; } log.push_raw(&buf, false); n += 1; }
    n
}

#[test]
fn hazard3_log_is_byte_for_byte_and_indexed() {
    let d = tmp("equal");
    let log = StepLog::create(&d, 1, "yosys", DEFAULT_CAP).unwrap();
    let lines = feed(&log, &fixture());
    let st = log.finish();
    assert_eq!(lines, 14_319);
    assert_eq!(st.lines, 14_319);
    assert_eq!(st.dropped_lines, 0);
    assert_eq!(std::fs::read(&log.log_path).unwrap(), std::fs::read(fixture()).unwrap());
    let mut r = LogReader::open(&log.log_path).unwrap();
    assert!(!r.rebuilt);
    assert_eq!(r.len(), 14_319);
    // search equals a direct scan of the input file
    let want = std::fs::read_to_string(fixture()).unwrap().lines().filter(|l| l.contains("Executing ABC pass")).count();
    assert!(want > 0);
    assert_eq!(r.search("Executing ABC pass").unwrap().len(), want);
    // random lines read by offset equal the input lines
    let input: Vec<String> = std::fs::read_to_string(fixture()).unwrap().lines().map(|s| s.to_string()).collect();
    for n in [0usize, 1, 17, 1000, 7777, 14_318] { assert_eq!(r.text(n).unwrap(), input[n]); }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn hundred_megabyte_feed_stops_at_the_cap_and_reports_the_drop() {
    let d = tmp("cap");
    let log = StepLog::create(&d, 1, "yosys", DEFAULT_CAP).unwrap();
    let line = vec![b'x'; 99].into_iter().chain(std::iter::once(b'\n')).collect::<Vec<u8>>(); // 100 bytes
    let total = 1_048_576u64; // 104,857,600 bytes = 100 MiB
    for _ in 0..total { log.push_raw(&line, false); }
    let st = log.finish();
    assert_eq!(st.lines, total);
    assert_eq!(st.bytes, total * 100);
    assert!(st.stored_bytes <= DEFAULT_CAP && st.stored_bytes > DEFAULT_CAP - 100);
    assert_eq!(st.dropped_lines, total - st.stored_bytes / 100);
    let tail = std::fs::read(&log.log_path).unwrap();
    let banner = format!("log truncated: {} lines not stored\n", st.dropped_lines);
    assert!(tail.ends_with(banner.as_bytes()));
    let _ = std::fs::remove_dir_all(d);
}

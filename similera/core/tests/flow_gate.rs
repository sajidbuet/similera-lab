// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Integration of GS-17 into the flow (feature/p1-core, integration job): the flow takes the build lock for the whole run and stops an
// Implementation or Bitstream run with DAT-005 when the data of the part is not installed, on the chip database path it is going to use.
//   gate_stops_implementation_without_data   no tools: a bundle layout with an empty data folder: DAT-005 before any tool, run fails, lock released
//   lock_is_held_during_the_run_and_released the lock exists when the run has started and is gone shortly after Done
//   no_gate_message_when_the_data_is_there   the same layout with the three data items present: no DAT-005 (the tool step then fails on the
//                                            missing nextpnr, which is not what is tested)
use similera_core::bundle::Tools;
use similera_core::datapack;
use similera_core::flow::{self, Cfg, Event, Step};
use similera_core::project::Project;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fixtures() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures") }

/// A bundle layout (data folder only) under a unique temp folder; the tool paths in it do not exist.
fn bundle_layout(tag: &str) -> PathBuf {
    let b = std::env::temp_dir().join(format!("similera-flow-gate-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    std::fs::create_dir_all(b.join("data").join("prjxray-db").join("artix7")).unwrap();
    std::fs::create_dir_all(b.join("data").join("chipdb")).unwrap();
    b
}

fn collect(job: &flow::Job) -> Vec<Event> {
    let mut evs = Vec::new();
    while let Ok(e) = job.rx.recv_timeout(Duration::from_secs(60)) {
        let done = matches!(e, Event::Done { .. });
        evs.push(e);
        if done { break; }
    }
    evs
}

/// The flow creates `<project>/build`, so the project is a copy of the fixture inside the temp bundle layout, never the fixture folder itself
/// (a `build` folder inside tests/fixtures/led4 breaks the directory copy of cli_flow.rs).
fn cfg_for(b: &Path) -> Cfg { cfg_for_part(b, None) }

fn cfg_for_part(b: &Path, part: Option<&str>) -> Cfg {
    let dst = b.join("proj");
    std::fs::create_dir_all(&dst).unwrap();
    for e in std::fs::read_dir(fixtures().join("led4")).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
    let mut proj = Project::load(&dst).unwrap();
    if let Some(p) = part { proj.part = p.into(); }
    let mut c = Cfg::from_project(&proj, &Tools::from_bundle(b));
    c.record = false; // no run folder
    c
}

/// OQ-45: on the default bundle (the 100T data only) a 50T project stops at the gate with the same clear DAT-005 message that names the
/// missing chip database and the import route, before any tool starts; it is not a confusing nextpnr failure.
#[test]
fn gate_names_the_missing_optional_chipdb_of_the_50t() {
    let b = bundle_layout("opt50");
    let x = b.join("data").join("prjxray-db").join("artix7");
    std::fs::create_dir_all(x.join("xc7a100t")).unwrap();
    std::fs::write(x.join("xc7a100t").join("tilegrid.json"), b"{}").unwrap();
    std::fs::write(b.join("data").join("chipdb").join("chipdb-xc7a100t.bin"), b"x").unwrap();
    let c = cfg_for_part(&b, Some("xc7a50tcsg324-1"));
    assert!(c.chipdb.ends_with("chipdb-xc7a50t.bin"), "the 50T part resolves to its own chip database: {}", c.chipdb.display());
    let job = flow::start(Arc::new(|| {}), vec![Step::Impl], c);
    let evs = collect(&job);
    let msgs: Vec<_> = evs.iter().filter_map(|e| if let Event::Msg(m) = e { Some(m.clone()) } else { None }).filter(|m| m.id == "DAT-005").collect();
    assert_eq!(msgs.len(), 1, "exactly one DAT-005 message");
    assert!(msgs[0].text.contains("chipdb-xc7a50t.bin"), "names the missing chip database: {}", msgs[0].text);
    assert!(msgs[0].text.contains("Settings > Device data"), "names the import route: {}", msgs[0].text);
    assert!(evs.iter().any(|e| matches!(e, Event::Finished { ok: false, .. })) && matches!(evs.last(), Some(Event::Done { ok: false })), "the run stops");
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn gate_stops_implementation_without_data() {
    let b = bundle_layout("nodata");
    let data = b.join("data");
    let job = flow::start(Arc::new(|| {}), vec![Step::Impl], cfg_for(&b));
    let evs = collect(&job);
    let dat: Vec<_> = evs.iter().filter_map(|e| if let Event::Msg(m) = e { Some(m.id.clone()) } else { None }).filter(|i| i == "DAT-005").collect();
    assert_eq!(dat.len(), 1, "exactly one DAT-005 message before any tool starts");
    assert!(evs.iter().any(|e| matches!(e, Event::Finished { ok: false, .. })), "the step is reported failed");
    assert!(matches!(evs.last(), Some(Event::Done { ok: false })), "the run is not ok");
    let t0 = Instant::now();
    while datapack::in_use(&data) && t0.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(50)); }
    assert!(!datapack::in_use(&data), "the build lock is released after the run");
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn lock_is_held_during_the_run_and_released() {
    let b = bundle_layout("lock");
    let data = b.join("data");
    // The run is over in microseconds (the gate refuses it), so the worker is held at its first `notify` call (right after `Started`, with the
    // lock taken) until the test has looked at the lock folder; later calls pass.
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let go_rx = std::sync::Mutex::new(go_rx);
    let first_call = std::sync::atomic::AtomicBool::new(true);
    let notify: flow::Notify = Arc::new(move || {
        if first_call.swap(false, std::sync::atomic::Ordering::SeqCst) { let _ = go_rx.lock().unwrap().recv_timeout(Duration::from_secs(10)); }
    });
    let job = flow::start(notify, vec![Step::Impl], cfg_for(&b));
    let first = job.rx.recv_timeout(Duration::from_secs(60)).expect("the run starts");
    assert!(matches!(first, Event::Started(Step::Impl)));
    assert!(datapack::in_use(&data), "the build lock exists while the run is going");
    let _ = go_tx.send(());
    // and `remove` / an import of the same data is refused meanwhile: the lock is what DAT-011 reads
    while let Ok(e) = job.rx.recv_timeout(Duration::from_secs(60)) { if matches!(e, Event::Done { .. }) { break; } }
    let t0 = Instant::now();
    while datapack::in_use(&data) && t0.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(50)); }
    assert!(!datapack::in_use(&data), "the build lock is gone after the run");
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn no_gate_message_when_the_data_is_there() {
    let b = bundle_layout("data");
    let x = b.join("data").join("prjxray-db").join("artix7");
    std::fs::create_dir_all(x.join("xc7a100t")).unwrap();
    std::fs::write(x.join("xc7a100t").join("tilegrid.json"), b"{}").unwrap();
    let proj = Project::load(&fixtures().join("led4")).unwrap();
    std::fs::create_dir_all(x.join(proj.part.trim().to_ascii_lowercase())).unwrap();
    let c = cfg_for(&b);
    std::fs::write(&c.chipdb, b"x").unwrap();
    let job = flow::start(Arc::new(|| {}), vec![Step::Impl], c);
    let evs = collect(&job);
    assert!(!evs.iter().any(|e| matches!(e, Event::Msg(m) if m.id == "DAT-005")), "no DAT-005 when the part's data is installed");
    let _ = std::fs::remove_dir_all(&b);
}

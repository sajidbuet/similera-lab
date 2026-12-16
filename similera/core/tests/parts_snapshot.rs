// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The generated board testbenches of the fixtures, compared with snapshots taken before the board-parts refactor (report 61 section 4): the
// Icarus testbench (a run and a live run), the Verilator timing testbench, the stimulus file and the live line must stay the same, byte for
// byte. `SIMILERA_SNAPSHOT_WRITE=1` writes the snapshots instead (only when the change of the text is intended and reviewed).
use similera_core::board::BoardPack;
use similera_core::boardsim::{self, Engine, Live, Mic, SimSpec, Timeline};
use similera_core::project::Project;
use std::path::PathBuf;

const FIXTURES: [&str; 16] = ["led4", "mini-cpu", "board-demo", "sensor-demo", "uart-hi", "uart-square", "vga-demo", "vga-mmcm", "vga-paddle", "vga-paddle320", "ps2-keys", "pmod-demo", "sd-demo", "xadc-demo", "qspi-demo", "eth-demo"];

fn root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures") }

/// The texts of one fixture: (variant name, text).
fn texts(name: &str) -> Vec<(String, String)> {
    let p = Project::load(&root().join(name)).expect("fixture loads");
    let m = boardsim::map(&p, &BoardPack::builtin("nexys_a7_100").unwrap());
    let mut tl = Timeline::default();
    if let Some(b) = m.inputs().find(|b| m.clock.as_deref() != Some(b.bit.as_str()) && !boardsim::model_driven(&m, &b.res)) { tl.changes.push(boardsim::Change { t_ns: 1_000, bit: b.bit.clone(), value: true }); }
    tl.set_temp(0, 20.0);
    tl.set_temp(4_000_000, 31.5);
    tl.set_tilt(2_000_000, 30.0, -10.0);
    tl.mic = Mic::tone(1000.0, 0.5);
    tl.mic_ramp(2_000_000, 3000.0, 1_000_000, true);
    tl.ps2_key(1_500_000, "a", 1_000_000).unwrap();
    tl.ps2_fast(3_000_000, true);
    tl.sd_insert(2_500_000, false);
    tl.sd_insert(3_500_000, true);
    tl.set_xadc(1_200_000, 3, boardsim::Wave::dc(0.25));
    tl.set_xadc(2_200_000, 16, boardsim::Wave::dc(60.0));
    let mut eth = boardsim::eth::EthCfg::default();
    for s in ["200us,arp", "1ms,ping,2,500us"] { let (t, x) = boardsim::eth::parse_timed_send(s).unwrap(); eth.send(t, &x, &root()).unwrap(); }
    eth.set_cable(3_000_000, false);
    eth.set_cable(3_800_000, true);
    tl.eth = Some(eth);
    let spec = SimSpec { run_ns: 5_000_000, timeline: tl.clone(), ..Default::default() };
    let mut out = vec![];
    let mut push = |k: &str, r: Result<String, String>| out.push((k.to_string(), r.unwrap_or_else(|e| format!("ERROR {e}\n"))));
    push("icarus", boardsim::testbench(&m, &spec));
    push("icarus-live", boardsim::testbench(&m, &SimSpec { live: Some(Live { ctl: "ctl.txt".into(), poll_ns: 100_000 }), ..spec.clone() }));
    let vs = SimSpec { engine: Engine::Verilator, ..spec.clone() };
    push("verilator", boardsim::testbench(&m, &vs));
    push("stim", boardsim::stim_text(&m, &spec));
    let fields = boardsim::live_fields(&m);
    push("live-line", Ok(boardsim::live_line(&m, &fields, 7, &tl, 4_500_000)));
    if boardsim::harness::eligible(&m, &[]).is_ok() {
        push("harness-wrapper", Ok(boardsim::harness::wrapper(&m, &[], "", false)));
        push("harness-main", Ok(boardsim::harness::main_cpp(&m, false)));
    }
    out
}

#[test]
fn generated_testbenches_match_the_snapshots() {
    let dir = root().join("parts-snapshot");
    let write = std::env::var("SIMILERA_SNAPSHOT_WRITE").map_or(false, |v| v == "1");
    if write { std::fs::create_dir_all(&dir).unwrap(); }
    let mut bad = vec![];
    for f in FIXTURES {
        for (k, t) in texts(f) {
            let file = dir.join(format!("{f}.{k}.txt"));
            // write mode leaves unchanged snapshots alone (their line ends stay as checked out)
            if write { if std::fs::read_to_string(&file).map_or(true, |w| w.replace("\r\n", "\n") != t) { std::fs::write(&file, &t).unwrap(); } continue; }
            // a checkout may turn the snapshots' line ends into CRLF (core.autocrlf)
            let want = std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("snapshot {} missing", file.display())).replace("\r\n", "\n");
            if want != t {
                let line = want.lines().zip(t.lines()).position(|(a, b)| a != b).unwrap_or(want.lines().count().min(t.lines().count()));
                bad.push(format!("{f}.{k}: first difference at line {}:\n  was: {:?}\n  now: {:?}", line + 1, want.lines().nth(line), t.lines().nth(line)));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-05: after Run Implementation on MINI-CPU the placed design is made by one rerun of the recorded nextpnr command with `--write` (the device pack
// does not pass `{placed}` yet), with the same FASM as the run, and every placed cell lands on a tile of
// the real X-Ray tile grid of the bundle. Runs only when SIMILERA_BUNDLE points at a bundle; otherwise it prints `skipped` and passes vacuously.
use similera_core::bundle::Tools;
use similera_core::cli;
use similera_core::floorplan::{self, Floorplan, Grid, Kind, Placed};
use std::path::Path;

fn bundle() -> Option<String> { std::env::var("SIMILERA_BUNDLE").ok().filter(|b| Path::new(b).join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

fn copy_dir(src: &Path, dst: &Path) { std::fs::create_dir_all(dst).unwrap(); for e in std::fs::read_dir(src).unwrap() { let e = e.unwrap(); if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } } }

#[test]
fn implementation_writes_the_placed_design_and_it_fits_the_tile_grid() {
    let Some(b) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE not set"); return };
    let base = std::env::temp_dir().join(format!("similera-floorplan-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let proj = base.join("mini-cpu");
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu"), &proj);
    let rc = cli::run(vec!["build".to_string(), proj.display().to_string(), "--to".into(), "impl".into(), "--bundle".into(), b.clone()]);
    assert_eq!(rc, 0, "Run Implementation failed");
    // the rc.3 bundle ships a device pack without `{placed}`: the placed design then comes from a rerun of the recorded nextpnr command,
    // which leaves the bitstream input, the report and the log of the run alone
    let build = proj.join("build");
    let snap = |n: &str| std::fs::read(build.join(n)).ok();
    let before = (snap("mini_board_top.fasm"), snap("mini_board_top_report.json"), snap("pnr.log"));
    let tools = Tools::from_bundle(Path::new(&b));
    let t0 = std::time::Instant::now();
    let (_, rerun) = floorplan::ensure_placed(&proj, "mini_board_top", &tools.nextpnr).expect("the placed design");
    eprintln!("placed design: rerun={rerun} in {:.1} s", t0.elapsed().as_secs_f64());
    assert_eq!(before, (snap("mini_board_top.fasm"), snap("mini_board_top_report.json"), snap("pnr.log")), "the outputs of the run are unchanged");
    assert!(!build.join("placed-rerun.fasm").exists());
    let (_, again) = floorplan::ensure_placed(&proj, "mini_board_top", &tools.nextpnr).unwrap();
    assert!(!again, "a fresh placed design is not made again");
    let p = Placed::load(&build, "mini_board_top").expect("the placed design");
    assert!(p.cells.len() > 300, "{} cells", p.cells.len());
    let t0 = std::time::Instant::now();
    let g = Grid::load(&tools.prjxray, &floorplan::device_of("xc7a100tcsg324-1")).expect("the tile grid of the bundle");
    eprintln!("tile grid: {} tiles, {}x{}, read in {:.0} ms", g.tiles.len(), g.w, g.h, t0.elapsed().as_secs_f64() * 1000.0);
    let f = Floorplan::new(&g, &p);
    assert!(f.unplaced.is_empty(), "cells whose site is not in the grid: {:?}", f.unplaced.iter().map(|&i| &p.cells[i].site).collect::<Vec<_>>());
    assert!(f.used_of(&g, Kind::Clb) > 10 && f.used_of(&g, Kind::Io) >= 16, "clb {} io {}", f.used_of(&g, Kind::Clb), f.used_of(&g, Kind::Io));
    assert!(f.used_of(&g, Kind::Clock) >= 1, "the clock buffer");
    let groups = p.groups();
    eprintln!("groups: {groups:?}");
    assert!(groups.iter().any(|(n, _)| n.ends_with(".sv")), "cells are grouped by their design file");
    let _ = std::fs::remove_dir_all(&base);
}

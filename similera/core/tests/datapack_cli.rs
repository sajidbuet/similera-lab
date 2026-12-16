// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Acceptance of GS-17 (spec 43, 5.6.9): the 11 checks, through the real `similera-cli data ...` command. The test pack is built here (a small 200T-shaped
// pack with synthetic files: the structural and hash rules do not depend on the content) and written to a scratch folder; the index of known packs is a
// fixture file passed with `--index`. Checks 1 and 8 build MINI-CPU with the real tools and need SIMILERA_BUNDLE (they print `skipped` and pass
// vacuously when it is unset: a report must say whether they ran); the extra `real_200t_data_*` test uses the 200T data of the bundle when present.
use similera_core::datapack::build::*;
use similera_core::pack::sha256_hex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp(name: &str) -> PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("similera-dpcli-{name}-{n:x}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_similera-cli")).args(args).output().expect("run similera-cli");
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
}

fn p(x: &Path) -> &str { x.to_str().unwrap() }

fn pack() -> Vec<(String, Vec<u8>)> {
    let chip: Vec<u8> = (0..30_000u32).flat_map(|i| i.wrapping_mul(2654435761).to_le_bytes()).collect();
    pack_files("artix7-xc7a200t", "Test 200T pack", "xc7a200t", &["xc7a200tfbg484-1"], &[
        ("prjxray-db/artix7/xc7a200t/tilegrid.json".into(), b"{\"tiles\":{}}".to_vec()),
        ("prjxray-db/artix7/xc7a200t/tileconn.json".into(), b"[]".to_vec()),
        ("prjxray-db/artix7/xc7a200t/node_wires.json".into(), b"{}".to_vec()),
        ("prjxray-db/artix7/xc7a200tfbg484-1/package_pins.csv".into(), b"pin,site\nA1,IOB\n".to_vec()),
        ("prjxray-db/artix7/xc7a200tfbg484-1/part.json".into(), b"{\"idcode\":\"0x3636093\"}".to_vec()),
        ("chipdb/chipdb-xc7a200t.bin".into(), chip),
        ("NOTICES.md".into(), b"test notice".to_vec()),
    ])
}

/// A data folder with the default set (the 100T): what a fresh install has.
fn fresh_data(d: &Path) -> PathBuf {
    let data = d.join("data");
    std::fs::create_dir_all(data.join("prjxray-db").join("artix7").join("xc7a100t")).unwrap();
    std::fs::create_dir_all(data.join("chipdb")).unwrap();
    std::fs::write(data.join("prjxray-db").join("artix7").join("xc7a100t").join("tilegrid.json"), b"{}").unwrap();
    std::fs::write(data.join("chipdb").join("chipdb-xc7a100t.bin"), b"default chip database").unwrap();
    data
}

fn index_file(d: &Path, zip: Option<&[u8]>, files: &[(String, Vec<u8>)]) -> PathBuf {
    let entry = match zip {
        Some(z) => serde_json::json!({ "id": "artix7-xc7a200t", "title": "Test 200T pack", "family": "artix7", "parts": ["xc7a200tfbg484-1"], "zip_sha256": sha256_hex(z), "tree_sha256": tree_of(files), "hint": "test" }),
        None => serde_json::json!({ "id": "artix7-xc7a200t", "title": "Test 200T pack", "family": "artix7", "parts": ["xc7a200tfbg484-1"], "zip_sha256": "to be recorded", "tree_sha256": "to be recorded", "hint": "test" }),
    };
    let f = d.join("index.json");
    std::fs::write(&f, serde_json::json!({ "format": 1, "packs": [entry] }).to_string()).unwrap();
    f
}

fn snapshot(root: &Path) -> BTreeMap<String, u64> {
    fn go(d: &Path, root: &Path, m: &mut BTreeMap<String, u64>) {
        if let Ok(rd) = std::fs::read_dir(d) { for e in rd.flatten() { let q = e.path(); let rel = q.strip_prefix(root).unwrap().display().to_string(); if q.is_dir() { m.insert(format!("{rel}/"), 0); go(&q, root, m); } else { m.insert(rel, std::fs::metadata(&q).map(|x| x.len()).unwrap_or(0)); } } }
    }
    let mut m = BTreeMap::new(); go(root, root, &mut m); m
}

fn cfg(d: &Path) -> PathBuf { d.join("cfg") }

fn import(data: &Path, zip: &Path, idx: &Path, d: &Path, extra: &[&str]) -> (i32, String, String) {
    let c = cfg(d);
    let mut a = vec!["data", "import", p(zip), "--data-dir", p(data), "--index", p(idx), "--config-dir", p(&c)];
    a.extend_from_slice(extra);
    run(&a)
}

// (2) a fresh install lists the default set installed and the other packs not installed
#[test]
fn check02_list_on_a_fresh_install() {
    let d = tmp("list"); let data = fresh_data(&d);
    let (rc, out, _) = run(&["data", "list", "--data-dir", p(&data)]);
    assert_eq!(rc, 0, "{out}");
    let row = |id: &str| out.lines().find(|l| l.starts_with(id)).unwrap_or_else(|| panic!("no row {id} in\n{out}")).to_string();
    assert!(row("artix7-xc7a100t").contains("Installed (default set)"), "{out}");
    assert!(row("artix7-xc7a50t").contains("Not installed"), "{out}");
    assert!(row("artix7-xc7a200t").contains("Not installed"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

// (3) a pack whose hash is in the index: verified from a zip and as a folder; `data verify` agrees
#[test]
fn check03_verified_zip_and_folder() {
    let d = tmp("ver"); let files = pack();
    for deflate in [false, true] {
        let data = fresh_data(&d.join(if deflate { "d" } else { "s" }));
        let z = zip_of(&files, deflate, b""); let zp = d.join(format!("pack-{deflate}.zip")); std::fs::write(&zp, &z).unwrap();
        let idx = index_file(&d, Some(&z), &files);
        let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
        assert_eq!(rc, 0, "{out}{err}");
        assert!(out.contains("installed artix7-xc7a200t (verified)"), "{out}");
        assert!(data.join("chipdb").join("chipdb-xc7a200t.bin").is_file());
        assert!(!data.join(".tmp").exists());
        // the pack's row is ok; the stand-in default chip database of this fixture is not the recorded one, so verify must flag exactly that row (exit 1)
        let (rc, vout, _) = run(&["data", "verify", "--data-dir", p(&data)]);
        assert!(vout.lines().any(|l| l.starts_with("ok") && l.contains("artix7-xc7a200t") && l.contains("match their recorded hashes")), "{vout}");
        assert!(vout.lines().any(|l| l.starts_with("FAIL") && l.contains("chipdb-xc7a100t.bin")), "{vout}");
        assert_eq!(vout.lines().filter(|l| l.starts_with("FAIL")).count(), 1, "{vout}");
        assert_eq!(rc, 1, "{vout}");
        let (_, lout, _) = run(&["data", "list", "--data-dir", p(&data), "--index", p(&idx)]);
        assert!(lout.lines().any(|l| l.starts_with("artix7-xc7a200t") && l.contains("Installed, verified")), "{lout}");
        // the same pack again: nothing to do, exit 0 (DAT-010)
        let (rc, _, err) = import(&data, &zp, &idx, &d, &[]);
        assert_eq!(rc, 0, "{err}"); assert!(err.contains("DAT-010"), "{err}");
    }
    // the same pack as a folder verifies by its tree hash
    let data = fresh_data(&d.join("f"));
    let z = zip_of(&files, false, b"");
    let idx = index_file(&d, Some(&z), &files);
    let folder = d.join("folder-pack"); write_folder(&folder, &files).unwrap();
    let (rc, out, err) = import(&data, &folder, &idx, &d, &[]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(out.contains("(verified)"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

// (4) one modified byte: in an uncovered place (the archive comment) the pack is unverified and needs --trust; in a data file it is refused whatever the user says
#[test]
fn check04_one_modified_byte() {
    let d = tmp("mod"); let files = pack();
    let z = zip_of(&files, false, b"");
    let idx = index_file(&d, Some(&z), &files);
    let zc = zip_of(&files, false, b"x");
    let zp = d.join("comment.zip"); std::fs::write(&zp, &zc).unwrap();
    let data = fresh_data(&d);
    // without --trust: exit 5, DAT-009, nothing written
    let before = snapshot(&data);
    let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
    assert_eq!(rc, 5, "{out}{err}"); assert!(err.contains("DAT-009") && err.contains("--trust"), "{err}");
    assert_eq!(snapshot(&data), before);
    // a --trust that does not match the pack's hash is refused too
    let (rc, _, err) = import(&data, &zp, &idx, &d, &["--trust", "000000000000"]);
    assert_eq!(rc, 5, "{err}");
    // the right prefix (12 digits of the SHA-256 printed by the first run) installs it as trusted-by-user
    let sha = out.split("SHA-256 ").nth(1).unwrap().trim().to_string();
    let (rc, out2, err2) = import(&data, &zp, &idx, &d, &["--trust", &sha[..12]]);
    assert_eq!(rc, 0, "{out2}{err2}");
    assert!(out2.contains("(trusted-by-user)"), "{out2}");
    let log = std::fs::read_to_string(cfg(&d).join("datapack-trust.jsonl")).unwrap();
    assert!(log.contains("trusted-by-user") && log.contains(&sha), "{log}");
    // a data byte changed in a stored entry: refused (DAT-003) with a correct --trust as well
    let data2 = fresh_data(&d.join("two"));
    let mut zb = z.clone();
    let at = zb.windows(12).position(|w| w == b"{\"tiles\":{}}").unwrap();
    zb[at + 3] ^= 1;
    let bp = d.join("bytes.zip"); std::fs::write(&bp, &zb).unwrap();
    let (rc, _, err) = import(&data2, &bp, &idx, &d, &["--trust", &sha[..12]]);
    assert_eq!(rc, 5, "{err}"); assert!(err.contains("DAT-003"), "{err}");
    assert!(!data2.join("chipdb").join("chipdb-xc7a200t.bin").exists());
    let _ = std::fs::remove_dir_all(&d);
}

// (5) traversal, absolute path, link or reparse entry, .exe, encrypted, unsupported method, over-declared size, bomb: each is refused with its id and leaves the data folder as it was
#[test]
fn check05_refusals_leave_the_data_folder_unchanged() {
    let d = tmp("ref"); let files = pack(); let data = fresh_data(&d); let idx = index_file(&d, None, &files);
    let base: Vec<ZipEntry> = files.iter().map(|(p, b)| ZipEntry::stored(p, b)).collect();
    let with = |e: ZipEntry| { let mut v = base.clone(); v.push(e); zip_bytes(&v, b"") };
    let over = {
        let mut f = pack(); f[2].1 = vec![7u8; 50_000];
        let mut m: serde_json::Value = serde_json::from_slice(&f[0].1).unwrap(); m["files"][1]["bytes"] = 100.into(); f[0].1 = serde_json::to_vec(&m).unwrap();
        let es: Vec<ZipEntry> = f.iter().map(|(p, b)| if p.ends_with("tileconn.json") { ZipEntry { declared_size: Some(100), ..ZipEntry::deflated(p, b) } } else { ZipEntry::stored(p, b) }).collect();
        zip_bytes(&es, b"")
    };
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("traversal", with(ZipEntry::stored("../evil.txt", b"x")), "DAT-004"),
        ("absolute", with(ZipEntry::stored("/abs/evil.txt", b"x")), "DAT-004"),
        ("drive", with(ZipEntry::stored("C:/evil.txt", b"x")), "DAT-004"),
        ("symlink", with(ZipEntry { made_by: (3 << 8) | 20, ext_attr: 0o120777 << 16, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/lnk", b"target") }), "DAT-004"),
        ("reparse", with(ZipEntry { ext_attr: 0x400, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/rp", b"x") }), "DAT-004"),
        ("exe", with(ZipEntry::stored("evil.exe", b"MZ")), "DAT-012"),
        ("dll-in-chipdb", with(ZipEntry::stored("chipdb/evil.dll", b"MZ")), "DAT-012"),
        ("encrypted", with(ZipEntry { flags: 1, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/enc", b"x") }), "DAT-002"),
        ("method", with(ZipEntry { method: 9, ..ZipEntry::stored("prjxray-db/artix7/xc7a200t/m9", b"x") }), "DAT-002"),
        ("bomb", with(ZipEntry::deflated("prjxray-db/artix7/xc7a200t/bomb", &vec![0u8; 10 << 20])), "DAT-006"),
        ("over-declared", over, "DAT-006"),
        ("not-a-zip", b"plain text, not a zip".to_vec(), "DAT-002"),
    ];
    let before = snapshot(&data);
    for (name, z, id) in cases {
        let zp = d.join(format!("{name}.zip")); std::fs::write(&zp, &z).unwrap();
        let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
        assert_eq!(rc, 5, "{name}: {out}{err}");
        assert!(err.contains(id), "{name}: expected {id}\n{err}");
        assert_eq!(snapshot(&data), before, "{name}: the data folder changed");
        assert!(!data.join(".tmp").exists(), "{name}: .tmp left behind");
    }
    let _ = std::fs::remove_dir_all(&d);
}

// (6) a staging folder left by a killed import is removed at the next start; a retry installs (the kill itself is the unit test `killed_import_leaves_only_tmp_and_a_retry_works`)
#[test]
fn check06_leftover_staging_folder_is_removed_and_a_retry_works() {
    let d = tmp("atomic"); let files = pack(); let data = fresh_data(&d);
    let z = zip_of(&files, true, b""); let zp = d.join("a.zip"); std::fs::write(&zp, &z).unwrap();
    let idx = index_file(&d, Some(&z), &files);
    std::fs::create_dir_all(data.join(".tmp").join("artix7-xc7a200t-leftover").join("chipdb")).unwrap();
    std::fs::write(data.join(".tmp").join("artix7-xc7a200t-leftover").join("chipdb").join("chipdb-xc7a200t.bin"), b"half a file").unwrap();
    let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(!data.join(".tmp").exists(), "the leftover staging folder is gone");
    let chip = std::fs::read(data.join("chipdb").join("chipdb-xc7a200t.bin")).unwrap();
    assert_ne!(chip, b"half a file");
    let _ = std::fs::remove_dir_all(&d);
}

// (7) remove deletes the pack and its record, leaves the default data, and is refused while a build holds a lock (DAT-011)
#[test]
fn check07_remove_and_in_use() {
    let d = tmp("rm"); let files = pack(); let data = fresh_data(&d);
    let z = zip_of(&files, false, b""); let zp = d.join("r.zip"); std::fs::write(&zp, &z).unwrap();
    let idx = index_file(&d, Some(&z), &files);
    let before_install = snapshot(&data);
    assert_eq!(import(&data, &zp, &idx, &d, &[]).0, 0);
    // a build holds a lock: refused, exit 1, nothing removed
    std::fs::create_dir_all(data.join(".locks")).unwrap(); std::fs::write(data.join(".locks").join("build.lock"), b"1").unwrap();
    let (rc, _, err) = run(&["data", "remove", "artix7-xc7a200t", "--data-dir", p(&data)]);
    assert_eq!(rc, 1, "{err}"); assert!(err.contains("DAT-011"), "{err}");
    assert!(data.join("chipdb").join("chipdb-xc7a200t.bin").is_file());
    std::fs::remove_file(data.join(".locks").join("build.lock")).unwrap();
    let (rc, out, err) = run(&["data", "remove", "artix7-xc7a200t", "--data-dir", p(&data)]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(!data.join("chipdb").join("chipdb-xc7a200t.bin").exists());
    assert!(!data.join("installed").join("artix7-xc7a200t.json").exists());
    let after: BTreeMap<_, _> = snapshot(&data).into_iter().filter(|(k, _)| !k.starts_with("installed") && !k.starts_with(".locks")).collect();
    assert_eq!(after, before_install, "only the pack's files are gone: the default data is untouched");
    let (rc, _, err) = run(&["data", "remove", "no-such-pack", "--data-dir", p(&data)]);
    assert_eq!(rc, 1, "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

// (9) the trust log records verified, trusted-by-user decisions; an unverified pack without --trust exits 5 with DAT-009
#[test]
fn check09_trust_log_round_trip() {
    let d = tmp("trust"); let files = pack();
    let z = zip_of(&files, false, b""); let zp = d.join("t.zip"); std::fs::write(&zp, &z).unwrap();
    let known = index_file(&d, Some(&z), &files);
    let data = fresh_data(&d);
    assert_eq!(import(&data, &zp, &known, &d, &[]).0, 0);
    let lines: Vec<String> = std::fs::read_to_string(cfg(&d).join("datapack-trust.jsonl")).unwrap().lines().map(|s| s.to_string()).collect();
    assert_eq!(lines.len(), 1);
    let rec: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(rec["verdict"], "verified"); assert_eq!(rec["source"], "t.zip"); assert_eq!(rec["id"], "artix7-xc7a200t");
    assert!(!lines[0].contains(p(&d)), "the log holds the file name only, never a full path");
    // not in the index: DAT-009, exit 5, no new log line
    let unknown = index_file(&d, None, &files);
    let data2 = fresh_data(&d.join("two"));
    let (rc, _, err) = import(&data2, &zp, &unknown, &d, &[]);
    assert_eq!((rc, err.contains("DAT-009")), (5, true), "{err}");
    assert_eq!(std::fs::read_to_string(cfg(&d).join("datapack-trust.jsonl")).unwrap().lines().count(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

// (10) a missing or newer index gives DAT-001; the data that is installed keeps working and an import then needs --trust
#[test]
fn check10_missing_or_newer_index() {
    let d = tmp("idx"); let files = pack(); let data = fresh_data(&d);
    let z = zip_of(&files, false, b""); let zp = d.join("i.zip"); std::fs::write(&zp, &z).unwrap();
    let newer = d.join("newer.json"); std::fs::write(&newer, "{\"format\":2,\"packs\":[]}").unwrap();
    let (rc, out, err) = run(&["data", "list", "--data-dir", p(&data), "--index", p(&newer)]);
    assert_eq!(rc, 1, "{out}{err}"); assert!(err.contains("DAT-001"), "{err}");
    assert!(out.contains("Installed (default set)"), "the default set still lists as installed: {out}");
    let (rc, _, err) = run(&["data", "list", "--data-dir", p(&data), "--index", p(&d.join("missing.json"))]);
    assert_eq!(rc, 1); assert!(err.contains("DAT-001"));
    let (rc, _, err) = import(&data, &zp, &newer, &d, &[]);
    assert_eq!(rc, 5, "{err}"); assert!(err.contains("DAT-001") && err.contains("DAT-009"), "an unusable index makes every pack unverified: {err}");
    let _ = std::fs::remove_dir_all(&d);
}

// (11) paths with spaces, non-ASCII letters and & (pack file and data folder)
#[test]
fn check11_odd_paths() {
    let d = tmp("odd"); let files = pack();
    let odd = d.join("Lab & Übung ä"); std::fs::create_dir_all(&odd).unwrap();
    let data = fresh_data(&odd);
    let z = zip_of(&files, true, b""); let zp = odd.join("pack 1 & 2 ä.zip"); std::fs::write(&zp, &z).unwrap();
    let idx = index_file(&d, Some(&z), &files);
    let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(data.join("chipdb").join("chipdb-xc7a200t.bin").is_file());
    let log = std::fs::read_to_string(cfg(&d).join("datapack-trust.jsonl")).unwrap();
    assert!(log.contains("pack 1 & 2 ä.zip"), "{log}");
    let _ = std::fs::remove_dir_all(&d);
}

// the instructor recipe: `data build` from a database folder, then import with the hashes it prints
#[test]
fn data_build_then_import_is_verified_when_the_hashes_are_in_the_index() {
    let d = tmp("build"); let db = d.join("db");
    for (p_, c) in [("xc7a200t/tilegrid.json", "{}"), ("xc7a200t/tileconn.json", "[]"), ("xc7a200t/node_wires.json", "{}"), ("xc7a200tfbg484-1/package_pins.csv", "p\n"), ("xc7a200tfbg484-1/part.json", "{}")] {
        let f = db.join(p_); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, c).unwrap();
    }
    let chip = d.join("chipdb-xc7a200t.bin"); std::fs::write(&chip, vec![5u8; 2048]).unwrap();
    let out_zip = d.join("built.zip");
    let (rc, out, err) = run(&["data", "build", "--db", p(&db), "--fabric", "xc7a200t", "--parts", "xc7a200tfbg484-1", "--chipdb", p(&chip), "--id", "artix7-xc7a200t", "--title", "Built pack", "--out", p(&out_zip)]);
    assert_eq!(rc, 0, "{out}{err}");
    let zsha = out.lines().find_map(|l| l.strip_prefix("zip_sha256  ")).unwrap().trim().to_string();
    let tsha = out.lines().find_map(|l| l.strip_prefix("tree_sha256 ")).unwrap().trim().to_string();
    assert_eq!(zsha, sha256_hex(&std::fs::read(&out_zip).unwrap()));
    let idx = d.join("index.json");
    std::fs::write(&idx, serde_json::json!({ "format": 1, "packs": [{ "id": "artix7-xc7a200t", "title": "Built pack", "zip_sha256": zsha, "tree_sha256": tsha }] }).to_string()).unwrap();
    let data = fresh_data(&d);
    let (rc, out, err) = import(&data, &out_zip, &idx, &d, &[]);
    assert_eq!(rc, 0, "{out}{err}"); assert!(out.contains("(verified)"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

// ------------------------------------------------------------------------------------------------------------ checks that need the tool bundle

fn bundle() -> Option<PathBuf> { std::env::var("SIMILERA_BUNDLE").ok().map(PathBuf::from).filter(|b| b.join("xilinx").join("nextpnr-himbaechel.exe").exists()) }

fn link_or_copy(src: &Path, dst: &Path) { if std::fs::hard_link(src, dst).is_err() { std::fs::copy(src, dst).unwrap(); } }

fn link_tree(src: &Path, dst: &Path, keep: &dyn Fn(&Path) -> bool) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap().flatten() {
        let (s, t) = (e.path(), dst.join(e.file_name()));
        if !keep(&s) { continue; }
        if s.is_dir() { link_tree(&s, &t, keep); } else { link_or_copy(&s, &t); }
    }
}

/// A bundle with the DEFAULT data set only (spec 5.6.2): the tools as they are, the 100T chip database, the X-Ray root files, mapping, cells_data, timings,
/// the `xc7a100t` fabric and the `xc7a100t*` package directories; no 50T, no 200T, no gridinfo, no harness. Files are hard-linked where possible.
fn default_set_bundle(src: &Path, dst: &Path) {
    for d in ["oss", "xilinx"] { link_tree(&src.join(d), &dst.join(d), &|_| true); }
    link_tree(&src.join("data").join("chipdb"), &dst.join("data").join("chipdb"), &|f| f.file_name().map_or(false, |n| n == "chipdb-xc7a100t.bin"));
    let xr = src.join("data").join("prjxray-db").join("artix7");
    link_tree(&xr, &dst.join("data").join("prjxray-db").join("artix7"), &|f| {
        if f.parent() != Some(xr.as_path()) || !f.is_dir() { return true; }
        let n = f.file_name().unwrap().to_string_lossy().to_string();
        if n == "gridinfo" || n == "harness" { return false; }
        !(n.starts_with("xc7a") && !n.starts_with("xc7a100t"))
    });
}

fn mini_cpu_copy(d: &Path) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("mini-cpu");
    let dst = d.join("mini");
    std::fs::create_dir_all(&dst).unwrap();
    for e in std::fs::read_dir(src).unwrap().flatten() { if e.path().is_file() { std::fs::copy(e.path(), dst.join(e.file_name())).unwrap(); } }
    dst
}

fn build_mini(b: &Path, proj: &Path) -> u64 {
    let (rc, out, err) = run(&["build", p(proj), "--bundle", p(b)]);
    assert_eq!(rc, 0, "build failed:\n{out}\n{err}");
    std::fs::metadata(proj.join("build").join("mini_board_top.bit")).map(|m| m.len()).or_else(|_| {
        // the bitstream folder of the flow: search for the .bit
        fn find(d: &Path) -> Option<PathBuf> { for e in std::fs::read_dir(d).ok()?.flatten() { let q = e.path(); if q.is_dir() { if let Some(f) = find(&q) { return Some(f); } } else if q.extension().map_or(false, |x| x == "bit") { return Some(q); } } None }
        find(proj).map(|f| std::fs::metadata(f).unwrap().len()).ok_or(())
    }).expect("a bitstream")
}

// (1) the default set builds MINI-CPU to 3,825,892 bytes
#[test]
fn check01_default_set_builds_mini_cpu() {
    let Some(src) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE is not set"); return };
    let d = tmp("default"); let b = d.join("bundle");
    default_set_bundle(&src, &b);
    assert!(!b.join("data").join("prjxray-db").join("artix7").join("xc7a200t").exists(), "the default set has no 200T fabric");
    let proj = mini_cpu_copy(&d);
    assert_eq!(build_mini(&b, &proj), 3_825_892);
    // and the part gate (DAT-005) names what is missing for a part whose data is not installed
    let other = d.join("p200"); std::fs::create_dir_all(&other).unwrap();
    for e in std::fs::read_dir(&proj).unwrap().flatten() { if e.path().is_file() { std::fs::copy(e.path(), other.join(e.file_name())).unwrap(); } }
    let t = std::fs::read_to_string(other.join("similera.proj")).unwrap().replace("xc7a100tcsg324-1", "xc7a200tfbg484-1");
    std::fs::write(other.join("similera.proj"), t).unwrap();
    let (rc, _, err) = run(&["build", p(&other), "--bundle", p(&b)]);
    assert_eq!(rc, 1, "{err}"); assert!(err.contains("DAT-005") && err.contains("xc7a200t"), "{err}");
    assert!(!other.join("runs").exists(), "no tool started: no run folder");
    let _ = std::fs::remove_dir_all(&d);
}

// (8) MINI-CPU still builds after a pack was installed and again after it was removed
#[test]
fn check08_mini_cpu_still_builds_after_install_and_remove() {
    let Some(src) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE is not set"); return };
    let d = tmp("after"); let b = d.join("bundle");
    default_set_bundle(&src, &b);
    let files = pack(); let z = zip_of(&files, true, b""); let zp = d.join("p.zip"); std::fs::write(&zp, &z).unwrap();
    let idx = index_file(&d, Some(&z), &files);
    let data = b.join("data");
    let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
    assert_eq!(rc, 0, "{out}{err}");
    assert_eq!(build_mini(&b, &mini_cpu_copy(&d)), 3_825_892, "after the install");
    let (rc, _, err) = run(&["data", "remove", "artix7-xc7a200t", "--data-dir", p(&data)]);
    assert_eq!(rc, 0, "{err}");
    let proj2 = d.join("again"); std::fs::create_dir_all(&proj2).unwrap();
    let m = mini_cpu_copy(&d.join("x"));
    for e in std::fs::read_dir(&m).unwrap().flatten() { if e.path().is_file() { std::fs::copy(e.path(), proj2.join(e.file_name())).unwrap(); } }
    assert_eq!(build_mini(&b, &proj2), 3_825_892, "after the remove");
    let _ = std::fs::remove_dir_all(&d);
}

// the real 200T data of the bundle, when it is there: a zip of 43 MiB of X-Ray data imports, verifies, and goes again (the chip database is a stand-in: the
// real 200T chip database is not in the bundle)
#[test]
fn real_200t_data_from_the_bundle_imports_and_verifies() {
    let Some(src) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE is not set"); return };
    let xr = src.join("data").join("prjxray-db").join("artix7");
    if !xr.join("xc7a200t").join("tilegrid.json").is_file() { eprintln!("skipped: the bundle has no xc7a200t data (trimmed bundle)"); return; }
    let d = tmp("real200"); let data = fresh_data(&d);
    let mut parts: Vec<String> = std::fs::read_dir(&xr).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("xc7a200t") && n != "xc7a200t").collect();
    parts.sort();
    let chip = d.join("chipdb-xc7a200t.bin"); std::fs::write(&chip, (0..(1u32 << 18)).flat_map(|i| i.wrapping_mul(2654435761).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let zp = d.join("real.zip");
    let part_csv = parts.join(",");
    let (rc, out, err) = run(&["data", "build", "--db", p(&xr), "--fabric", "xc7a200t", "--parts", &part_csv, "--chipdb", p(&chip), "--id", "artix7-xc7a200t", "--title", "Real 200T data", "--out", p(&zp)]);
    assert_eq!(rc, 0, "{out}{err}");
    let zsha = out.lines().find_map(|l| l.strip_prefix("zip_sha256  ")).unwrap().trim().to_string();
    let idx = d.join("index.json");
    std::fs::write(&idx, serde_json::json!({ "format": 1, "packs": [{ "id": "artix7-xc7a200t", "title": "Real 200T data", "zip_sha256": zsha }] }).to_string()).unwrap();
    let t0 = std::time::Instant::now();
    let (rc, out, err) = import(&data, &zp, &idx, &d, &[]);
    eprintln!("real 200T data: {} parts, zip {} bytes, import {:.2} s", parts.len(), std::fs::metadata(&zp).unwrap().len(), t0.elapsed().as_secs_f32());
    assert_eq!(rc, 0, "{out}{err}"); assert!(out.contains("(verified)"), "{out}");
    // the pack's files all match; the only FAIL is the stand-in default chip database of this fixture
    let (rc, vout, _) = run(&["data", "verify", "--data-dir", p(&data)]);
    assert!(vout.lines().any(|l| l.starts_with("ok") && l.contains("artix7-xc7a200t") && l.contains("match their recorded hashes")), "{vout}");
    assert_eq!(vout.lines().filter(|l| l.starts_with("FAIL")).count(), 1, "{vout}");
    assert_eq!(rc, 1, "{vout}");
    assert_eq!(run(&["data", "remove", "artix7-xc7a200t", "--data-dir", p(&data)]).0, 0);
    let _ = std::fs::remove_dir_all(&d);
}

// OQ-42 (known issue of 2026-12-04): the shipped index of known packs carries the recorded size and hashes of the packs the author built, so those packs
// import as `verified` (the project hosts nothing; a pack from anywhere with these hashes is the same pack)
fn shipped_index() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("packs").join("datapacks.index.json") }

#[test]
fn the_shipped_index_has_recorded_hashes_for_the_built_packs() {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(shipped_index()).unwrap()).unwrap();
    let packs = j["packs"].as_array().expect("packs");
    assert!(packs.len() >= 2);
    let hex64 = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    for pk in packs {
        let id = pk["id"].as_str().unwrap();
        assert!(hex64(pk["zip_sha256"].as_str().unwrap_or("")), "{id}: zip_sha256 is not recorded: {}", pk["zip_sha256"]);
        assert!(hex64(pk["tree_sha256"].as_str().unwrap_or("")), "{id}: tree_sha256 is not recorded: {}", pk["tree_sha256"]);
        assert!(pk["zip_bytes"].as_u64().unwrap_or(0) > 1_000_000, "{id}: zip_bytes is not recorded: {}", pk["zip_bytes"]);
        assert!(!pk["parts"].as_array().unwrap().is_empty(), "{id}: no parts");
    }
}

// a rebuild of the 200T pack from the same inputs gives the recorded zip (the build is deterministic: fixed time stamps, sorted entries) and imports as
// verified through the SHIPPED index; it needs the 200T X-Ray data (an untrimmed bundle) and the real 200T chip database (SIMILERA_CHIPDB_200T)
#[test]
fn a_rebuild_of_the_200t_pack_matches_the_shipped_index_and_verifies() {
    let Some(src) = bundle() else { eprintln!("skipped: SIMILERA_BUNDLE is not set"); return };
    let xr = src.join("data").join("prjxray-db").join("artix7");
    if !xr.join("xc7a200t").join("tilegrid.json").is_file() { eprintln!("skipped: the bundle has no xc7a200t data (trimmed bundle)"); return; }
    let Some(chip) = std::env::var("SIMILERA_CHIPDB_200T").ok().map(PathBuf::from).filter(|c| c.is_file()) else { eprintln!("skipped: SIMILERA_CHIPDB_200T is not set (the real 200T chip database is not in a bundle)"); return };
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(shipped_index()).unwrap()).unwrap();
    let rec = j["packs"].as_array().unwrap().iter().find(|x| x["id"] == "artix7-xc7a200t").expect("the 200T entry");
    let parts: Vec<String> = rec["parts"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    let d = tmp("rebuild200"); let data = fresh_data(&d);
    let zp = d.join("rebuilt.zip");
    let (rc, out, err) = run(&["data", "build", "--db", p(&xr), "--fabric", "xc7a200t", "--parts", &parts.join(","), "--chipdb", p(&chip), "--id", "artix7-xc7a200t", "--title", rec["title"].as_str().unwrap(), "--out", p(&zp)]);
    assert_eq!(rc, 0, "{out}{err}");
    let zsha = out.lines().find_map(|l| l.strip_prefix("zip_sha256  ")).unwrap().trim().to_string();
    let tsha = out.lines().find_map(|l| l.strip_prefix("tree_sha256 ")).unwrap().trim().to_string();
    assert_eq!(zsha, rec["zip_sha256"].as_str().unwrap(), "the rebuilt zip differs from the recorded one (a different X-Ray copy or chip database?)");
    assert_eq!(tsha, rec["tree_sha256"].as_str().unwrap());
    assert_eq!(std::fs::metadata(&zp).unwrap().len(), rec["zip_bytes"].as_u64().unwrap());
    let (rc, out, err) = import(&data, &zp, &shipped_index(), &d, &[]);
    assert_eq!(rc, 0, "{out}{err}"); assert!(out.contains("(verified)"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

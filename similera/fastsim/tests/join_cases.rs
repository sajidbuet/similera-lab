//! The joined loop against bytes that the JavaScript wrote: the small cases in `tests/join_cases` (the format is in `src/bin/fastsim-join.rs`), and broken
//! kernels.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
#[path = "../src/bin/fastsim-join.rs"]
#[allow(dead_code)]
mod tool;
use tool::{read_case, Case};

fn cases() -> Vec<(String, Case)> {
    let mut l: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/join_cases")).unwrap().map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "case")).collect();
    l.sort();
    l.into_iter().map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), read_case(&std::fs::read(&p).unwrap()).unwrap())).collect()
}

#[test]
fn same_bytes_as_the_js() {
    let l = cases(); assert!(l.len() >= 10); for (n, c) in &l { if let Err(e) = c.compare() { panic!("{n}: {e}"); } }
}

/// A kernel that is cut off or has a wrong byte gives an error or some module, but nothing stops the program.
#[test]
fn broken_kernels_do_not_panic() {
    let mut s = 1u32; let mut random = |n: usize| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; s as usize % n };
    for (n, mut c) in cases() {
        if c.built.comb.len() > 3000 { continue; } let good = c.built.clone();
        for round in 0..150 {
            c.built = good.clone(); let k = random(c.built.kernels.len() + 1);
            let code = if k == 0 { &mut c.built.comb } else { &mut c.built.kernels[k - 1].tr }; let at = random(code.len());
            if round % 5 == 0 { code.truncate(at); } else { code[at] = random(256) as u8; }
            let why = match c.run() { Ok(r) => r.why, Err(e) => e }; assert!(!why.contains("the optimiser stopped"), "{n}: a panic in round {round}");
        }
    }
}

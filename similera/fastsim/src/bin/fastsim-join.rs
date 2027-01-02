//! Compares `module::module` with the JavaScript it was ported from: `fastsim-join <case file or folder>... [--write <folder>] [--time <runs>]`. A case file
//! holds the inputs of one call of `start` in `web/js/fast/engine.js` and what it made of them, as a list of fields, each a length (u32, little endian) and the
//! bytes. `--write` stores the modules that differ (`.rust.wasm`, `.js.wasm`); `--time` measures `module()`. Exit code 0 when all cases are equal.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::module::{module, Built, Edge, Kernel, Loop, Opts, Signal};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Case { pub built: Built, pub opts: Opts, probe: Vec<Vec<u8>>, error: Option<String>, bin: Vec<u8>, meta: Vec<String> }

struct Fields<'a>(&'a [u8]);
impl<'a> Fields<'a> {
    fn bytes(&mut self) -> Result<&'a [u8], String> {
        let (n, rest) = self.0.split_at_checked(4).ok_or("the case ends too early")?;
        let (f, rest) = rest.split_at_checked(u32::from_le_bytes(n.try_into().unwrap()) as usize).ok_or("the case ends too early")?; self.0 = rest; Ok(f)
    }
    fn text(&mut self) -> Result<String, String> { Ok(String::from_utf8_lossy(self.bytes()?).into_owned()) }
    fn list(&mut self) -> Result<Vec<String>, String> {
        let t = self.text()?; Ok(if t.is_empty() { vec![] } else { t.split('\0').map(String::from).collect() })
    }
    fn num<T: std::str::FromStr>(&mut self) -> Result<T, String> { num(&self.text()?) }
}
fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> { s.parse().map_err(|_| format!("no number: {s}")) }
fn nums<T: std::str::FromStr>(s: &str) -> Result<Vec<T>, String> { if s.is_empty() { Ok(vec![]) } else { s.split(',').map(num).collect() } }

pub fn read_case(data: &[u8]) -> Result<Case, String> {
    let mut f = Fields(data); let clk = f.text()?; let flags: Vec<bool> = f.bytes()?.iter().map(|b| *b == b'1').collect();
    let [clk_read, fuse, skip, debug, pair, opt, fast, four] = flags[..] else { return Err("flags".into()) };
    let (least, most) = (f.text()?, f.text()?); let (computed, watch, inputs) = (f.list()?, f.list()?, f.list()?);
    let opts = Opts {
        clk, clk_read, computed, watch, inputs, pair, fuse, skip, opt, fast, debug, least: if least.is_empty() { 64 } else { num(&least)? }, most: if most
            .is_empty() { 1024 } else {
            num(&most)?
        }
    };
    let total = f.num()?; let image = f.bytes()?.to_vec(); let regions = f.text()?.strip_prefix('r').map(nums).transpose()?;
    let planes = f.text()?.strip_prefix('p')
        .map(|t| t.split(';').filter(|q| !q.is_empty()).map(|q| nums(q)?.try_into().map_err(|_| "plane".to_string())).collect::<Result<Vec<[u32; 4]>,
            String>>()).transpose()?;
    let sig = f.text()?.split('\x01').filter(|q| !q.is_empty()).map(|q| {
        let q: Vec<&str> = q.split('\0').collect(); let [name, offset, width, bytes, fill, four, array] = q[..] else { return Err("signal".to_string()) };
        Ok((name.to_string(), Signal {
            offset: num(offset)?, width: num(width)?, bytes: num(bytes)?, fill: num(fill)?, four: four == "1",
            array: if array.is_empty() { None } else { nums(array)?.try_into().ok() }
        }))
    }).collect::<Result<_, String>>()?;
    let comb = f.bytes()?.to_vec(); let mut kernels = vec![];
    for _ in 0..f.num::<usize>()? {
        kernels.push(Kernel {
            name: f.text()?, off: f.num()?, four: f.text()? == "1", edge: Edge::parse(&f.text()?), tr: f.bytes()?.to_vec(), sa: f.bytes()?.to_vec(),
            pu: f.bytes()?.to_vec()
        });
    }
    let probe = f.text()?.strip_prefix('p').map(|t| t.split(';').map(nums).collect::<Result<_, _>>()).transpose()?.unwrap_or_default();
    let error = f.text()?.strip_prefix("error ").map(String::from); let bin = f.bytes()?.to_vec(); let meta = f.text()?.split('\0').map(String::from).collect();
    Ok(Case { built: Built { comb, kernels, image, total, sig, regions, planes, four }, opts, probe, error, bin, meta })
}
impl Case {
    /// The module for this case; the runs of the logic kernel are answered with what the JS saw.
    pub fn run(&self) -> Result<Loop, String> {
        let mut seen = self.probe.iter();
        module(&self.built, &self.opts, &mut |_, at| {
            let v = seen.next().ok_or("one run too many")?; if v.len() == at.len() { Ok(v.clone()) } else { Err("other addresses".into()) }
        })
    }
    /// Says what differs from the JS; nothing when all is equal.
    pub fn compare(&self) -> Result<(), String> {
        let r = match (self.run(), &self.error) {
            (Err(_), Some(_)) => return Ok(()), (Err(e), None) => return Err(format!("error here only: {e}")),
            (Ok(_), Some(e)) => return Err(format!("error in the JS only: {e}")), (Ok(r), None) => r
        };
        let list = |v: Vec<String>| v.join(","); let funcs = list(r.funcs.iter().map(|q| q.1.unwrap_or(0).to_string()).collect());
        let checks = list(r.start_check.iter().map(|q| q.to_string()).collect());
        let mut meta = vec![r.ring_at.to_string(), r.rec.to_string(), r.items.to_string(), r.pages.to_string(), (r.simple as u8).to_string(), (r.joined as u8)
            .to_string(), funcs, checks, r.why.clone()];
        let s = r.stats;
        meta.push(if !r.joined { String::new() } else if s[4] == 0 { format!("{},{},{},{},,", s[0], s[1], s[2], s[3]) } else {
            list(s.iter().map(|q| q.to_string()).collect())
        });
        if let Some(i) = (0..meta.len()).find(|i| self.meta.get(*i) != Some(&meta[*i])) {
            return Err(format!("field {i}: JS {:?}, here {:?}", self.meta.get(i), meta[i]));
        }
        if r.bytes == self.bin { return Ok(()); }
        let at = r.bytes.iter().zip(&self.bin).position(|(a, b)| a != b).unwrap_or(r.bytes.len().min(self.bin.len()));
        Err(format!("byte {at} differs; JS {} bytes, here {}", self.bin.len(), r.bytes.len()))
    }
}

fn collect(p: &Path, o: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if p.is_dir() {
        let mut l: Vec<_> = std::fs::read_dir(p)?.collect::<Result<_, _>>()?; l.sort_by_key(|e| e.path());
        for e in l { let p = e.path(); if p.is_dir() || p.extension().is_some_and(|e| e == "case") { collect(&p, o)?; } }
    } else {
        o.push(p.into());
    }
    Ok(())
}

#[allow(dead_code)] // the tests use this file as a module
fn main() -> Result<(), String> {
    let (mut files, mut write, mut runs) = (vec![], None, 0usize); let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--write" => write = args.next().map(PathBuf::from), "--time" => runs = args.next().and_then(|n| n.parse().ok()).unwrap_or(5),
            _ => collect(Path::new(&a), &mut files).map_err(|e| format!("{a}: {e}"))?
        }
    }
    let (mut equal, mut joined, mut simple, mut errors, mut four, mut wrong) = (0, 0, 0, 0, 0, 0);
    let mut why = std::collections::BTreeMap::<String, usize>::new();
    for f in &files {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        let c = read_case(&std::fs::read(f).map_err(|e| e.to_string())?).map_err(|e| format!("{name}: {e}"))?;
        if runs > 0 {
            let mut t: Vec<f64> = (0..runs).map(|_| { let t = Instant::now(); let _ = std::hint::black_box(c.run()); t.elapsed().as_secs_f64() * 1e3 })
                .collect();
            t.sort_by(f64::total_cmp);
            println!("{name}: {} kernels, {} bytes in, {} out, {} runs: median {:.2} ms, best {:.2}, worst {:.2}", c.built.kernels.len(), c.built.comb.len() + c
                .built.kernels.iter().map(|k| k.tr.len() + k.sa.len() + k.pu.len()).sum::<usize>(), c.bin.len(), runs, t[t.len() / 2], t[0], t[t.len() - 1]);
            continue;
        }
        four += c.built.four as usize;
        if c.error.is_some() { errors += 1; } else if c.meta.get(5).is_some_and(|j| j == "1") { joined += 1; } else { simple += 1; }
        if let Some(w) = c.error.as_ref().map(|e| format!("error: {e}")).or(c.meta.get(8).filter(|w| !w.is_empty()).cloned()) {
            *why.entry(w).or_default() += 1;
        }
        match c.compare() {
            Ok(()) => equal += 1,
            Err(e) => {
                wrong += 1; if wrong <= 20 { println!("DIFFERENT {}: {e}", f.display()); }
                if let Some(d) = &write {
                    let _ = std::fs::create_dir_all(d); let _ = std::fs::write(d.join(format!("{name}.js.wasm")), &c.bin);
                    if let Ok(r) = c.run() { let _ = std::fs::write(d.join(format!("{name}.rust.wasm")), r.bytes); }
                }
            }
        }
    }
    if runs == 0 {
        println!("{} cases ({four} with four states): {equal} equal, {wrong} different; joined {joined}, simple loop {simple}, errors {errors}", files.len());
        for (w, n) in why { println!("  {n} x {w}"); }
    }
    if wrong > 0 { std::process::exit(1); } Ok(())
}

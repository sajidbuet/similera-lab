//! similera-celox: a live board run with Celox (phase 9h). The native form of `web/js/fast/board.js`: it reads the generated testbench, the control
//! file, and writes the VCD and the VGA pictures of a run as Icarus and the Verilator program do, so SIMILERA needs no other path for it.
//!
//! similera-celox <request.json> [--all-pictures] [--speed <part of the board's speed>]   (the options are for tests)
//! The request: tb (the testbench), vvp (Icarus' compiled file), log (Icarus' messages, a text), dir, files (the design's sources), defines, state (a
//! file for the line "on|<ms>" when the run starts), cap (bytes: before the VCD gets larger it is written anew from the time reached, so a run has no
//! end for its size; only the window's older part is lost). Exit code 3: the design is not for this engine, and stdout has the reason after `OFF`; Icarus
//! does the run then. Without a stop the run has no end (SIMILERA stops the process).
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
mod compile;
mod engine;
mod initial_memory;
use engine::Hybrid;
use similera_fastsim::{accept::accept, module::Opts, prep, testbench::{self, Dir, MonitorText, Testbench}, vga::{Feed, Monitor}};
use std::{cell::Cell, collections::HashMap, fmt::Write as _, io::{Seek as _, Write as _}, path::{Path, PathBuf}, time::{Duration, Instant}};

/// Stdout before the reason, when the design is left to Icarus.
const OFF: &str = "SIMILERA celox off: ";
/// At most this much VCD a second: a design that changes its outputs all the time runs slower instead.
const MAX_BYTES_S: f64 = 1.5e6;
/// At least this long between two pictures written; the simulation goes on at its speed in between.
const PICTURE: Duration = Duration::from_millis(40);
/// Pictures a second for a design in a shortened timing (its picture takes less than SHORT_NS of board time), as in the Verilator program: the
/// samples' simulation modes count on it.
const SHORT_FPS: f64 = 15.0;
const SHORT_NS: f64 = 10e6;

type R<T> = Result<T, String>;
struct Request { tb: PathBuf, vvp: PathBuf, log: String, dir: PathBuf, files: Vec<PathBuf>, defines: Vec<String>, state: Option<PathBuf>, cap: u64 }

fn text(p: &Path) -> R<String> { std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("cannot read {}: {e}", p.display())) }
fn request(p: &Path) -> R<Request> {
    let v: serde_json::Value = serde_json::from_str(&text(p)?).map_err(|e| e.to_string())?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string(); let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    Ok(Request { tb: s("tb").into(), vvp: s("vvp").into(), log: s("log"), dir: s("dir").into(), files: list("files").into_iter().map(PathBuf::from).collect(), defines: list("defines"), state: v["state"].as_str().map(PathBuf::from), cap: v["cap"].as_u64().unwrap_or(u64::MAX) })
}

/// Where the monitor's lines are: the ports, and for each the bits [(bit of the port, bit of the word)]; the word is {hs, vs, R, G, B}.
struct VgaLines { ports: Vec<String>, bits: Vec<Vec<(u32, u32)>> }
fn vga_lines(m: &MonitorText, tb: &Testbench) -> R<VgaLines> {
    let mut o = VgaLines { ports: vec![], bits: vec![] };
    for (i, x) in [Some(&m.hs), Some(&m.vs)].into_iter().chain(m.rgb.iter().map(Option::as_ref)).enumerate() {
        let Some(x) = x else { continue }; let bad = || "the VGA lines are not plain port bits".to_string();
        let (port, bit) = match x.split_once('[') { Some((p, b)) => (p, b.strip_suffix(']').and_then(|b| b.parse().ok()).ok_or_else(bad)?), None => (x.as_str(), 0u32) };
        if port.is_empty() || !port.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || tb.width_of(port) > 32 { return Err(bad()); }
        let k = o.ports.iter().position(|p| p == port).unwrap_or_else(|| { o.ports.push(port.into()); o.bits.push(vec![]); o.ports.len() - 1 });
        o.bits[k].push((bit, 13 - i as u32));
    }
    Ok(o)
}

struct Ready { tb: Testbench, e: Hybrid, out: Vec<String>, vga: Option<VgaLines> }

/// Compiles the design of a live run; an error is the reason why the engine does not take it.
fn compile_run(q: &Request) -> R<Ready> {
    let (tb, vvp) = (testbench::read_testbench(&text(&q.tb)?)?, text(&q.vvp)?);
    let files: Vec<(String, String)> = q.files.iter().map(|f| Ok((f.display().to_string().replace('\\', "/"), text(f)?))).collect::<R<_>>()?;
    let a = accept(&vvp, "dut", &tb.clk); let pt = prep::port_trouble(&files, &q.log);
    if !a.ok || !pt.is_empty() { return Err(a.reasons.first().cloned().unwrap_or(if pt.is_empty() { "the design is not in the checked set".into() } else { pt })); }
    if let Some(x) = a.x_run.first() { return Err(format!("an unknown value (x) can appear while the design runs: {x}")); }
    let ports = testbench::ports_of(&vvp)?; if ports.iter().any(|p| p.dir == Dir::Inout) { return Err("an inout port".into()); }
    let mut head = String::new(); for d in &q.defines { let (k, v) = d.split_once('=').unwrap_or((d, "1")); let _ = writeln!(head, "`define {k} {v}"); }
    let read = |g: &str| -> R<String> {
        let places = std::iter::once(q.dir.join(g)).chain(q.files.iter().filter_map(|f| f.parent().map(|d| d.join(g)))); // an absolute name stays as it is
        for p in places { if p.is_file() { return text(&p); } } Err(format!("missing file {g}"))
    };
    let (src, _) = prep::prepare(&files, &read, &a.shared)?; let (mut top, mut extra) = (tb.top.clone(), None);
    if !tb.params.is_empty() {
        let rg = |n: u32| if n > 1 { format!("[{}:0] ", n - 1) } else { String::new() }; top = "similera_fast_top".into();
        let list: Vec<String> = ports.iter().map(|p| format!("{} wire {}{}", if p.dir == Dir::Input { "input" } else { "output" }, rg(p.width), p.name)).collect();
        let join: Vec<String> = ports.iter().map(|p| format!(".{0}({0})", p.name)).collect();
        extra = Some(("src/similera_fast_top.sv".to_string(), format!("module {top}({}); {} #({}) dut({}); endmodule\n", list.join(", "), tb.top, tb.params, join.join(", "))));
    }
    let set = |comb: bool| -> Vec<(String, String)> { src.iter().map(|(n, t)| (format!("src/{}", n.trim_start_matches('/')), format!("{head}{}", if comb { testbench::comb(t) } else { t.clone() }))).chain(extra.clone()).collect() };
    // four states and two; the two compiles do not depend on each other
    let both = |f: &[(String, String)]| std::thread::scope(|s| {
        let one = |four| { let (f, top) = (f, top.as_str()); std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, move || compile::compile(top, f, four)).map_err(|e| e.to_string()) };
        let (a, b) = (one(true)?, one(false)?); let end = |h: std::thread::ScopedJoinHandle<'_, R<_>>| h.join().unwrap_or_else(|_| Err("Celox stopped with an internal error".into())); let (a, b) = (end(a), end(b)); Ok::<_, String>((a?, b?))
    });
    let (b4, b2) = match both(&set(true)) { Ok(x) => x, Err(e) => if src.iter().all(|(_, t)| testbench::comb(t) == *t) { return Err(e) } else { both(&set(false))? } };
    let out: Vec<String> = tb.dump.iter().filter(|n| tb.wires.contains(n)).cloned().collect(); let vga = match &tb.monitor { Some(m) => Some(vga_lines(m, &tb)?), None => None };
    let watch: Vec<String> = out.iter().chain(vga.iter().flat_map(|v| &v.ports)).cloned().collect();
    if let Some(n) = watch.iter().find(|n| !b4.sig.contains_key(*n)) { return Err(format!("the output {n} is not driven")); }
    let inputs = ports.iter().filter(|p| p.dir == Dir::Input && p.name != tb.clk).map(|p| p.name.clone()).collect();
    let mut cfg = wasmtime::Config::new(); cfg.cranelift_opt_level(wasmtime::OptLevel::Speed); let en = wasmtime::Engine::new(&cfg).map_err(|e| e.to_string())?;
    let mut e = Hybrid::new(&en, &b4, b2, Opts { clk: tb.clk.clone(), clk_read: a.clk_read, computed: a.computed, watch, inputs, ..Default::default() }, &a.state)?;
    for (n, v) in &tb.init { if *n != tb.clk { e.m.write(n, v); } }
    e.m.write(&tb.clk, &[false]); e.m.init()?;
    Ok(Ready { tb, e, out, vga })
}

/// The VCD: short names for the signals, a time line only when the time changes.
struct Vcd { file: std::fs::File, head: String, part: u32, len: u64, buf: String, now: Option<u64>, names: HashMap<String, (String, bool)>, bytes: u64 }
impl Vcd {
    fn send(&mut self) -> R<()> { self.file.write_all(self.buf.as_bytes()).map_err(|e| format!("cannot write the waveform: {e}"))?; self.bytes += self.buf.len() as u64; self.len += self.buf.len() as u64; self.buf.clear(); Ok(()) }
    /// Starts the file again with the header; the caller gives the time and every value next. The number of the part in
    /// the first lines tells a reader that it must read from the start.
    fn restart(&mut self) -> R<()> {
        self.file.set_len(0).and_then(|_| self.file.rewind()).map_err(|e| format!("cannot start the waveform again: {e}"))?;
        (self.len, self.now) = (0, None); self.part += 1; self.buf = self.head.replacen("part 1\n", &format!("part {}\n", self.part), 1); Ok(())
    }
    fn at(&mut self, t: u64) { if self.now != Some(t) { let _ = writeln!(self.buf, "#{t}"); self.now = Some(t); } }
    fn line(&mut self, n: &str, s: &str) {
        let Some((id, wide)) = self.names.get(n) else { return };
        if *wide { let _ = writeln!(self.buf, "b{} {id}", short(s)); } else { let _ = writeln!(self.buf, "{s}{id}"); }
    }
}
/// A value without its leading zeros; one stays before an x or z, as readers repeat a leading x or z.
fn short(s: &str) -> &str { let n = s.len() - s.trim_start_matches('0').len(); &s[if s[n..].starts_with('1') { n } else { n.saturating_sub(1) }..] }
fn id(k: usize) -> String { let c = |k: usize| (33 + k as u8) as char; if k >= 90 { format!("{}{}", c(k % 90), c(k / 90)) } else { c(k).to_string() } }
fn xz(v: u64, m: u64, w: u32) -> String { (0..w).rev().map(|i| match (v >> i & 1, m >> i & 1) { (0, 0) => '0', (1, 0) => '1', (1, _) => 'x', _ => 'z' }).collect() }
fn word(b: &[u8]) -> u64 { u64::from_le_bytes(b[..8].try_into().unwrap()) }

fn live(r: Ready, all_pictures: bool, speed: f64, cap: u64) -> R<()> {
    let Ready { tb, mut e, out, vga } = r; let period = 2.0 * tb.half_ns; let half = (tb.half_ns * 1000.0).round() as u64;
    let poll = (tb.poll_ns / period).round().max(1.0) as i64; let widths: Vec<u32> = out.iter().map(|n| tb.width_of(n)).collect();
    let mut val: Vec<(String, Vec<bool>)> = tb.init.iter().map(|(n, v)| { let mut v = v.clone(); v.resize(tb.width_of(n) as usize, false); (n.clone(), v) }).collect();
    let show = |v: &[bool]| v.iter().rev().map(|b| if *b { '1' } else { '0' }).collect::<String>();
    // the header, as vvp writes it
    let mut names = HashMap::new(); let mut h = "$version\n\tSIMILERA with Celox, part 1\n$end\n$timescale\n\t1ps\n$end\n$scope module similera_board_tb $end\n".to_string();
    for (k, n) in tb.dump.iter().map(String::as_str).chain(["similera_live_t"]).enumerate() {
        let (w, i) = (tb.width_of(n), id(k)); let kind = if n == "similera_live_t" || val.iter().any(|q| q.0 == n) { "reg" } else { "wire" };
        let _ = writeln!(h, "$var {kind} {w} {i} {n}{} $end", if w > 1 { format!(" [{}:0]", w - 1) } else { String::new() }); names.insert(n.to_string(), (i, w > 1));
    }
    h += "$upscope $end\n$enddefinitions $end\n";
    let file = std::fs::File::create(&tb.vcd).map_err(|e| format!("cannot write {}: {e}", tb.vcd))?;
    let mut o = Vcd { file, head: h.clone(), part: 1, len: 0, buf: h, now: None, names, bytes: 0 };
    let mut last: Vec<(u64, u64)> = vec![(0, 0); out.len()]; let mut shown: Vec<String> = vec![String::new(); out.len()];
    fn outputs(o: &mut Vcd, e: &Hybrid, out: &[String], shown: &mut [String], t: u64) { for (n, s) in out.iter().zip(shown) { let q = e.m.bits(n); if q != *s { o.at(t); o.line(n, &q); *s = q; } } }
    o.at(0); o.buf += "$dumpvars\n"; for n in &tb.dump { if let Some(q) = val.iter().find(|q| q.0 == *n) { o.line(n, &show(&q.1)); } }
    outputs(&mut o, &e, &out, &mut shown, 0); o.line("similera_live_t", "0"); o.buf += "$end\n"; o.send()?;
    // the monitor
    let written: Cell<Option<Instant>> = Cell::new(None); let trouble: Cell<Option<String>> = Cell::new(None); let mut index: Option<std::fs::File> = None; let dir = tb.monitor.as_ref().map(|m| PathBuf::from(&m.dir)).unwrap_or_default();
    let mut mon = tb.monitor.as_ref().map(|m| Monitor::new(m.modes.clone(), m.tol, |n: &str, b: &[u8]| {
        let r = if n == "index.txt" {
            if index.is_none() { index = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(n)).ok(); }
            match &mut index { Some(f) => f.write_all(b), None => Err(std::io::Error::other("cannot open index.txt")) }
        } else { written.set(Some(Instant::now())); std::fs::write(dir.join(n), b) };
        if let Err(e) = r { trouble.set(Some(format!("cannot write the VGA picture {n}: {e}"))); }
    }));
    let mut feed = Feed::new(vga.map(|v| v.bits).unwrap_or_default()); let vga_at = 16 * out.len();
    // what the inputs (or the start) just gave: recorded above; the monitor gets it here
    macro_rules! noted { ($t:expr) => {{ e.m.note(0)?; let t = $t; e.m.drain(|_, q| if let Some(m) = &mut mon { feed.feed(t, &q[vga_at..], m); })?; }}; }
    noted!(0.0);
    let (mut clocks, mut tick, mut seq, mut slice) = (0u64, false, None::<i64>, poll); let mut first = true;
    let (mut t0, mut base) = (Instant::now(), 0u64); let (mut budget, mut tb_) = (MAX_BYTES_S / 5.0, t0); let mut short: Option<(Instant, i64)> = None;
    loop {
        let (s0, n0) = (Instant::now(), o.bytes); let mut left = slice;
        if let Some(m) = &mut mon { m.want = all_pictures || written.get().is_none_or(|t| t.elapsed() >= PICTURE); }
        while left > 0 {
            let from = clocks; let d = e.run(left.min(i32::MAX as i64) as i32)?;
            e.m.drain(|w, q| {
                let n = 2 * from + w as u64 + 1; if let Some(m) = &mut mon { feed.feed(n as f64 * tb.half_ns, &q[vga_at..], m); }
                for i in 0..out.len() {
                    let now = (word(&q[16 * i..]), word(&q[16 * i + 8..])); if now == last[i] && !shown[i].is_empty() && !first { continue; } last[i] = now;
                    let s = xz(now.0, now.1, widths[i]); if s != shown[i] { o.at(half * n); o.line(&out[i], &s); shown[i] = s; }
                }
            })?;
            clocks += d as u64; left -= d as i64; if let Some(m) = &mut mon { m.advance(2.0 * clocks as f64 * tb.half_ns); }
            if e.m.failed() { o.send()?; return Err("the design does not come to rest".into()); }
            if d <= 0 { o.send()?; return Err("the engine stopped".into()); }
            if o.buf.len() > 65536 { o.send()?; }
            if let Some(e) = trouble.take() { return Err(e); }
        }
        first = false; o.send()?;
        // the pace: never ahead of the board, not more waveform than the window can take, and 15 pictures a second in a shortened timing
        let s1 = Instant::now(); let ms = |d: Duration| d.as_secs_f64() * 1e3; let used = ms(s1 - s0).max(0.02); let sim_ms = (clocks - base) as f64 * period / 1e6 / speed;
        slice = ((slice as f64 * 4.0).min(slice as f64 * 8.0 / used).min(10e6 * speed / period) / poll as f64).round().max(1.0) as i64 * poll;
        budget = (MAX_BYTES_S / 5.0).min(budget + (s1 - tb_).as_secs_f64() * MAX_BYTES_S - (o.bytes - n0) as f64); tb_ = s1;
        let mut wait = (sim_ms - ms(s1 - t0)).max(-budget * 1e3 / MAX_BYTES_S);
        if sim_ms < ms(s1 - t0) - 50.0 { t0 = s1; base = clocks; } // behind the board: no catching up later
        if let (Some(m), false) = (&mon, all_pictures) {
            let (n, ns) = m.pictures();
            if ns > 0.0 && ns < SHORT_NS {
                let (t, n1) = *short.get_or_insert((s1, n)); let ahead = (n - n1) as f64 * 1e3 / SHORT_FPS - ms(s1 - t);
                if ahead < -100.0 { short = Some((s1, n)); } wait = wait.max(ahead); slice = slice.min(((ns / period / 2.0) as i64 / poll).max(1) * poll);
            } else { short = None; }
        }
        if wait > 0.5 { std::thread::sleep(Duration::from_secs_f64(wait.min(1e3) / 1e3)); }
        // a poll of the testbench: the heartbeat, then the control line
        let t = half * 2 * clocks; tick = !tick; let beat = if tick { "1" } else { "0" };
        if o.len > cap - (cap / 10).max(1 << 20).min(cap / 2) { // a slice (8 ms of work) writes less than this margin
            o.restart()?; o.at(t); o.buf += "$dumpvars\n";
            for (n, v) in val.iter().filter(|q| tb.dump.contains(&q.0)) { o.line(n, &show(v)); }
            for (n, s) in out.iter().zip(&shown) { o.line(n, s); }
            o.line("similera_live_t", beat); o.buf += "$end\n";
        } else { o.at(t); o.line("similera_live_t", beat); }
        let w: Vec<i64> = std::fs::read_to_string(&tb.ctl).unwrap_or_default().split_whitespace().map_while(|x| x.parse().ok()).collect();
        if w.len() == tb.fields.len() + 2 && w[0] == w[w.len() - 1] && Some(w[0]) != seq {
            seq = Some(w[0]); let old = val.clone();
            for ((n, k), v) in tb.fields.iter().zip(&w[1..]) { if let Some(b) = val.iter_mut().find(|q| q.0 == *n).and_then(|q| q.1.get_mut(*k)) { *b = v & 1 == 1; } }
            let mut any = false; // all changes first, then the design, as in the testbench
            for (n, v) in val.iter().zip(&old).filter(|(a, b)| a != b).map(|(a, _)| a) { e.m.write(n, v); o.line(n, &show(v)); any = true; }
            // the engine compares with the last levels it noted: it must know the ones the inputs just gave, or it misses an output that the next
            // clock edge sets back
            if any { e.m.poke()?; outputs(&mut o, &e, &out, &mut shown, t); last.fill((0, 0)); first = true; noted!(2.0 * clocks as f64 * tb.half_ns); }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect(); let t = Instant::now();
    let Some(file) = args.first() else { println!("similera-celox <request.json> [--all-pictures] [--speed <x>]: SIMILERA's live board runs with Celox"); std::process::exit(2) };
    let off = |why: &str| -> ! { println!("{OFF}{}", why.lines().next().unwrap_or("").chars().take(200).collect::<String>()); std::process::exit(3) };
    let q = match request(Path::new(file)) { Ok(q) => q, Err(e) => off(&e) };
    let ready = std::thread::scope(|s| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || compile_run(&q)).unwrap().join().unwrap_or_else(|_| Err("internal error".into())));
    let ready = match ready { Ok(r) => r, Err(e) => off(&e) };
    if let Some(p) = &q.state { let _ = std::fs::write(p, format!("on|{}", t.elapsed().as_millis())); }
    println!("SIMILERA celox on: ready after {} ms", t.elapsed().as_millis());
    if let Err(e) = live(ready, args.iter().any(|a| a == "--all-pictures"), args.iter().position(|a| a == "--speed").and_then(|i| args.get(i + 1)?.parse().ok()).filter(|x| *x > 0.0).unwrap_or(1.0), q.cap) { println!("SIMILERA error: {e}"); std::process::exit(1); }
}

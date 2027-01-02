//! The compiled loop in Wasmtime: the native form of `instantiate` and `hybrid` in `web/js/fast/engine.js`.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
use similera_fastsim::module::{self, Built, Edge, Loop, Opts, Part, Signal};
use wasmtime::{Engine, Global, Instance, Linker, Memory, MemoryType, Module, Store, TypedFunc, Val};

type R<T> = Result<T, String>;
fn text(e: wasmtime::Error) -> String { format!("{e:#}").lines().next().unwrap_or("").to_string() }

/// One running loop with its memory.
pub struct Machine {
    st: Store<()>, mem: Memory, run: TypedFunc<i32, i32>, init: TypedFunc<(), ()>, poke: TypedFunc<(), ()>, note: TypedFunc<i32, i32>, ptr: Global, err: Global,
    pub info: Loop, built: Built,
}

fn memory(st: &mut Store<()>, b: &Built, pages: u32) -> R<Memory> {
    let mem = Memory::new(&mut *st, MemoryType::new(pages, None).map_err(text)?).map_err(text)?;
    mem.write(&mut *st, 0, &b.image).map_err(|e| e.to_string())?; Ok(mem)
}
fn kernel(en: &Engine, st: &mut Store<()>, mem: Memory, code: &[u8]) -> R<Instance> {
    let m = Module::new(en, code).map_err(text)?; let mut lk = Linker::new(en); lk.define(&*st, "env", "memory", mem).map_err(text)?;
    lk.define_unknown_imports_as_traps(&m).map_err(text)?; lk.instantiate(st, &m).map_err(text)
}

impl Machine {
    pub fn new(en: &Engine, b: &Built, o: &Opts) -> R<Machine> {
        // the logic kernel alone, for the look whether a clock reaches a block through a submodule
        let mut paper: Option<(Store<()>, Memory, Instance)> = None;
        let mut probe = |set: &[(u32, u8)], get: &[u32]| -> Result<Vec<u8>, String> {
            if paper.is_none() { let mut st = Store::new(en, ()); let mem = memory(&mut st, b, b.total.div_ceil(65536) + 1)?; let i = kernel(en, &mut st, mem, &b.comb)?; paper = Some((st, mem, i)); }
            let (st, mem, i) = paper.as_mut().unwrap();
            for &(a, v) in set { mem.data_mut(&mut *st)[a as usize] = v; }
            let f = i.get_func(&mut *st, "run").ok_or("a kernel without its function")?; let mut out = vec![Val::I32(0); f.ty(&*st).results().len()]; f.call(&mut *st, &[], &mut out).map_err(text)?;
            Ok(get.iter().map(|&a| mem.data(&*st)[a as usize]).collect())
        };
        let info = module::module(b, o, &mut probe)?;
        match Self::start(en, b, info) {
            Err(e) if o.fuse => { // the runtime does not take the joined loop: the simple one
                let mut m = Self::start(en, b, module::module(b, &Opts { fuse: false, ..o.clone() }, &mut probe)?)?; m.info.why = format!("fuse: {e}"); Ok(m)
            }
            r => r,
        }
    }
    fn start(en: &Engine, b: &Built, info: Loop) -> R<Machine> {
        let mut st = Store::new(en, ()); let mem = memory(&mut st, b, info.pages)?; let mut lk = Linker::new(en); lk.define(&st, "e", "m", mem).map_err(text)?;
        for (i, (part, _)) in info.funcs.iter().enumerate() {
            let code = match *part { Part::Comb => &b.comb, Part::Whole(k) => &b.kernels[k].tr, Part::Sample(k) => &b.kernels[k].sa, Part::Publish(k) => &b.kernels[k].pu };
            let ins = kernel(en, &mut st, mem, code)?; let f = ins.get_func(&mut st, "run").ok_or("a kernel without its function")?; lk.define(&st, "k", &i.to_string(), f).map_err(text)?;
        }
        let m = Module::new(en, &info.bytes).map_err(text)?; let i = lk.instantiate(&mut st, &m).map_err(text)?;
        let (run, init, poke, note) = (i.get_typed_func(&mut st, "run").map_err(text)?, i.get_typed_func(&mut st, "init").map_err(text)?, i.get_typed_func(&mut st, "poke").map_err(text)?, i.get_typed_func(&mut st, "note").map_err(text)?);
        let (ptr, err) = (i.get_global(&mut st, "ptr").ok_or("no list pointer")?, i.get_global(&mut st, "err").ok_or("no error flag")?);
        Ok(Machine { st, mem, run, init, poke, note, ptr, err, info, built: b.clone() })
    }
    pub fn data(&self) -> &[u8] { self.mem.data(&self.st) }
    pub fn run(&mut self, n: i32) -> R<i32> { self.run.call(&mut self.st, n).map_err(text) }
    pub fn settle(&mut self) -> R<()> { self.init.call(&mut self.st, ()).map_err(text) }
    pub fn init(&mut self) -> R<()> {
        self.settle()?;
        for &k in &self.info.start_check {
            let k = &self.built.kernels[k]; let d = self.data(); let v = d[k.off as usize] & 1 == 1; let x = self.built.four && k.four && d[k.off as usize + 1] & 1 == 1;
            if !x && if k.edge == Edge::Pos { v } else { !v } { return Err("a computed clock that is active from the start".into()); }
        }
        Ok(())
    }
    pub fn poke(&mut self) -> R<()> { self.poke.call(&mut self.st, ()).map_err(text) }
    pub fn note(&mut self, t: i32) -> R<()> { self.note.call(&mut self.st, t).map(|_| ()).map_err(text) }
    pub fn failed(&mut self) -> bool { self.err.get(&mut self.st).i32() != Some(0) }
    /// Sets an input; `v`: bit 0 first. The filler bits above the width keep what the engine put there.
    pub fn write(&mut self, n: &str, v: &[bool]) {
        let Some(s) = self.built.sig.get(n).cloned() else { return }; let (o, k, four) = (s.offset as usize, s.width.div_ceil(8) as usize, self.built.four);
        let image: Vec<u8> = self.built.image[o + k..o + 2 * k].to_vec(); let d = self.mem.data_mut(&mut self.st);
        for i in 0..k {
            d[o + i] = (0..8).filter(|b| 8 * i + b < s.width as usize && v.get(8 * i + b) == Some(&true)).fold(0, |a, b| a | 1 << b);
            if four { d[o + k + i] = image[i] & if 8 * i + 8 > s.width as usize { (255u32 << (s.width % 8)) as u8 } else { 0 }; }
        }
    }
    /// The value as text, highest bit first: 0, 1, x or z.
    pub fn bits(&self, n: &str) -> String {
        let Some(s) = self.built.sig.get(n) else { return String::new() }; let (o, k, d) = (s.offset as usize, s.width.div_ceil(8) as usize, self.data());
        let bit = |p: usize, i: usize| d[p + i / 8] >> (i % 8) & 1 == 1;
        (0..s.width as usize).rev().map(|i| match (bit(o, i), self.built.four && bit(o + k, i)) { (a, false) => if a { '1' } else { '0' }, (true, true) => 'x', _ => 'z' }).collect()
    }
    /// Gives every record of the change list to `f` (its number: 2 * clock + 0 rising or 1 falling; then the items), and empties the list.
    pub fn drain(&mut self, mut f: impl FnMut(u32, &[u8])) -> R<()> {
        let (at, rec) = (self.info.ring_at as usize, self.info.rec as usize); let end = self.ptr.get(&mut self.st).i32().unwrap_or(0) as usize; let d = self.mem.data(&self.st);
        for q in d.get(at..end).ok_or("the change list is damaged")?.chunks_exact(rec) { f(u32::from_le_bytes(q[..4].try_into().unwrap()), &q[8..]); }
        self.ptr.set(&mut self.st, Val::I32(at as i32)).map_err(text)
    }
}

/// Two engines for one design: four-state while a register is still x, two-state from then on. Only for designs in which the check found no way for x to come
/// back. The change list has the same form (value, unknown bits) in both.
pub struct Hybrid { pub m: Machine, en: Engine, two: Built, opts: Opts, look: Vec<String>, names: Vec<String>, state: Phase }
#[derive(PartialEq)] enum Phase { Four, Hold, Two }
impl Hybrid {
    pub fn new(en: &Engine, four: &Built, two: Built, opts: Opts, state: &[String]) -> R<Hybrid> {
        let m = Machine::new(en, four, &opts)?;
        let mut names: Vec<String> = four.sig.keys().filter(|n| !n.starts_with('$') && two.sig.contains_key(*n)).cloned().collect(); names.sort();
        // look at the registers the check named as state, and at the inputs; at everything if a name does not fit
        let st: Vec<String> = state.iter().chain(opts.inputs.iter().filter(|n| four.sig.contains_key(*n))).cloned().collect();
        let look = if st.iter().all(|n| four.sig.contains_key(n) && two.sig.contains_key(n)) { st } else { names.clone() };
        Ok(Hybrid { m, en: en.clone(), two, opts, look, names, state: Phase::Four })
    }
    /// No unknown bit left in what decides the future; only the bits that exist count (the rest of a byte is filled with ones).
    fn clean(&self) -> bool {
        let u = self.m.data();
        self.look.iter().all(|n| {
            let s = &self.m.built.sig[n]; if !s.four { return true; } let [w, stride, count] = s.array.unwrap_or([s.width, s.bytes, 1]).map(|x| x as usize);
            let by = w.div_ceil(8); let base = (s.offset + s.bytes) as usize;
            (0..count).all(|k| (0..by).all(|i| u[base + k * stride + i] & if 8 * i + 8 > w { (1u32 << (w % 8)) as u8 - 1 } else { 255 } == 0))
        })
    }
    fn switch(&mut self) -> R<bool> {
        let mut f = Machine::new(&self.en, &self.two, &Opts { pair: true, ..self.opts.clone() })?;
        // Only the bits of each signal go over: in the two-state program `wire w = sw[0]` has the byte of `sw`, and the bits above its width are filled with
        // ones here (until 2027-01-01 they went into sw[7:1]). The registers and inputs come last, so that what decides the future is never covered by a wire.
        for n in self.names.iter().filter(|n| !self.look.contains(n)).chain(&self.look) {
            let (a, b) = (&self.m.built.sig[n], &self.two.sig[n]); let shape = |s: &Signal| s.array.unwrap_or([s.width, s.bytes, 1]).map(|x| x as usize);
            let ([w, sa, count], [w2, sb, count2]) = (shape(a), shape(b)); if a.bytes != b.bytes || w != w2 || count != count2 { return Ok(false); }
            let (from, to) = (&self.m.data()[a.offset as usize..], &mut f.mem.data_mut(&mut f.st)[b.offset as usize..]);
            for k in 0..count { for i in 0..w.div_ceil(8) {
                let m = if 8 * i + 8 > w { (1u8 << (w % 8)) - 1 } else { 255 }; let q = &mut to[k * sb + i]; *q = *q & !m | from[k * sa + i] & m;
            } }
        }
        f.settle()?; self.m = f; self.state = Phase::Two; Ok(true)
    }
    pub fn run(&mut self, n: i32) -> R<i32> {
        if self.state == Phase::Four && self.clean() && !self.switch()? { self.state = Phase::Hold; }
        self.m.run(n)
    }
}

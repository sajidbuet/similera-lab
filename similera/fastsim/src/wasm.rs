//! A small WebAssembly reader and writer for the kernels that Celox writes: sections, and one function body as a list of instructions.
//! Port of `web/js/fast/wasm.js`. Encodings from the WebAssembly core specification, chapter 5.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.

/// Value types and the empty block type.
pub const VOID: u8 = 64;
pub const I32: u8 = 127;
pub const I64: u8 = 126;

/// The opcodes used by the other files, with the names of the specification (`I64_ADD` is `i64.add`).
pub mod op {
    pub const UNREACHABLE: u8 = 0; pub const NOP: u8 = 1; pub const BLOCK: u8 = 2; pub const LOOP: u8 = 3; pub const IF: u8 = 4; pub const ELSE: u8 = 5;
    pub const END: u8 = 11;
    pub const BR: u8 = 12; pub const BR_IF: u8 = 13; pub const BR_TABLE: u8 = 14; pub const RETURN: u8 = 15; pub const CALL: u8 = 16;
    pub const CALL_INDIRECT: u8 = 17;
    pub const DROP: u8 = 26; pub const SELECT: u8 = 27; pub const SELECT_T: u8 = 28;
    pub const LOCAL_GET: u8 = 32; pub const LOCAL_SET: u8 = 33; pub const LOCAL_TEE: u8 = 34; pub const GLOBAL_GET: u8 = 35; pub const GLOBAL_SET: u8 = 36;
    pub const I32_LOAD: u8 = 40; pub const I64_LOAD: u8 = 41; pub const I32_LOAD8_S: u8 = 44; pub const I32_LOAD8_U: u8 = 45; pub const I32_LOAD16_S: u8 = 46;
    pub const I32_LOAD16_U: u8 = 47;
    pub const I64_LOAD8_S: u8 = 48; pub const I64_LOAD8_U: u8 = 49; pub const I64_LOAD16_S: u8 = 50; pub const I64_LOAD16_U: u8 = 51;
    pub const I64_LOAD32_S: u8 = 52; pub const I64_LOAD32_U: u8 = 53;
    pub const I32_STORE: u8 = 54; pub const I64_STORE: u8 = 55; pub const I32_STORE8: u8 = 58; pub const I32_STORE16: u8 = 59; pub const I64_STORE8: u8 = 60;
    pub const I64_STORE16: u8 = 61; pub const I64_STORE32: u8 = 62;
    pub const MEMORY_SIZE: u8 = 63; pub const MEMORY_GROW: u8 = 64; pub const I32_CONST: u8 = 65; pub const I64_CONST: u8 = 66; pub const F32_CONST: u8 = 67;
    pub const F64_CONST: u8 = 68;
    pub const I32_EQZ: u8 = 69; pub const I32_EQ: u8 = 70; pub const I32_NE: u8 = 71; pub const I32_LT_S: u8 = 72; pub const I32_GT_S: u8 = 74;
    pub const I32_GE_S: u8 = 78; pub const I32_GE_U: u8 = 79;
    pub const I64_EQZ: u8 = 80; pub const I64_EQ: u8 = 81; pub const I64_NE: u8 = 82; pub const I64_LT_S: u8 = 83; pub const I64_LT_U: u8 = 84;
    pub const I64_GT_S: u8 = 85; pub const I64_GT_U: u8 = 86;
    pub const I64_LE_S: u8 = 87; pub const I64_LE_U: u8 = 88; pub const I64_GE_S: u8 = 89; pub const I64_GE_U: u8 = 90;
    pub const I32_CLZ: u8 = 103; pub const I32_CTZ: u8 = 104; pub const I32_POPCNT: u8 = 105; pub const I32_ADD: u8 = 106; pub const I32_SUB: u8 = 107;
    pub const I32_AND: u8 = 113; pub const I32_OR: u8 = 114; pub const I32_XOR: u8 = 115; pub const I32_SHL: u8 = 116; pub const I32_SHR_U: u8 = 118;
    pub const I32_ROTR: u8 = 120;
    pub const I64_CLZ: u8 = 121; pub const I64_CTZ: u8 = 122; pub const I64_POPCNT: u8 = 123; pub const I64_ADD: u8 = 124; pub const I64_SUB: u8 = 125;
    pub const I64_MUL: u8 = 126;
    pub const I64_DIV_U: u8 = 128; pub const I64_REM_U: u8 = 130; pub const I64_AND: u8 = 131; pub const I64_OR: u8 = 132; pub const I64_XOR: u8 = 133;
    pub const I64_SHL: u8 = 134; pub const I64_SHR_S: u8 = 135; pub const I64_SHR_U: u8 = 136; pub const I64_ROTR: u8 = 138;
    pub const I32_WRAP_I64: u8 = 167; pub const I64_EXTEND_I32_S: u8 = 172; pub const I64_EXTEND_I32_U: u8 = 173;
    pub const I32_EXTEND8_S: u8 = 192; pub const I32_EXTEND16_S: u8 = 193; pub const I64_EXTEND8_S: u8 = 194; pub const I64_EXTEND16_S: u8 = 195;
    pub const I64_EXTEND32_S: u8 = 196;
    pub const PREFIX_FC: u8 = 0xfc; pub const PREFIX_FD: u8 = 0xfd; pub const MEMORY_COPY: u32 = 10; pub const MEMORY_FILL: u32 = 11;
}

/// One instruction with its immediates.
#[derive(Clone, Debug, PartialEq)]
pub enum Ins {
    /// no immediates
    Op(u8),
    /// block, loop, if with a value type or `VOID`
    Block(u8, u8),
    /// block, loop, if with the index of a type
    BlockT(u8, i64),
    /// br, br_if, call, and the local and global instructions
    Idx(u8, u32),
    /// global.get or call that gives a value of this type (known to who wrote it; not written out)
    Typed(u8, u32, u8),
    Table(Box<[u32]>, u32),
    /// opcode, alignment, offset
    Mem(u8, u32, u32),
    /// a store to the change list: `ptr` is no constant, but it never points into the design's state
    List(u8, u32, u32),
    I32(i32),
    I64(i64),
    F32([u8; 4]),
    F64([u8; 8]),
    SelectT(Box<[u8]>),
    /// a prefixed instruction: prefix, number, the immediates as they were
    Pre(u8, u32, Box<[u8]>),
    /// no instruction: a mark in the text of the loop, with locals that are read there
    Mark(&'static str, Box<[u32]>),
}

impl Ins {
    /// The opcode; a mark counts as `nop`.
    pub fn op(&self) -> u8 {
        match self {
            Ins::Op(o) | Ins::Block(o, _) | Ins::BlockT(o, _) | Ins::Idx(o, _) | Ins::Typed(o, ..) | Ins::Mem(o, ..) | Ins::List(o, ..) | Ins::Pre(o, ..) => *o,
            Ins::Table(..) => op::BR_TABLE, Ins::I32(_) => op::I32_CONST, Ins::I64(_) => op::I64_CONST, Ins::F32(_) => op::F32_CONST,
            Ins::F64(_) => op::F64_CONST,
            Ins::SelectT(_) => op::SELECT_T, Ins::Mark(..) => op::NOP,
        }
    }
    /// The local of a local.get, local.set or local.tee.
    pub fn local(&self) -> Option<u32> { match self { Ins::Idx(op::LOCAL_GET..=op::LOCAL_TEE, l) => Some(*l), _ => None } }
    pub fn is_mark(&self, name: &str) -> bool { matches!(self, Ins::Mark(n, _) if *n == name) }
    /// Appends the encoding.
    pub fn emit(&self, o: &mut Vec<u8>) {
        match self {
            Ins::Mark(..) => o.push(op::NOP), Ins::Op(q @ (op::MEMORY_SIZE | op::MEMORY_GROW)) => o.extend([*q, 0]), Ins::Op(q) => o.push(*q),
            Ins::Block(q, t) => o.extend([*q, *t]),
            Ins::BlockT(q, t) => { o.push(*q); sleb(o, *t); }
            Ins::Idx(q, i) | Ins::Typed(q, i, _) => { o.push(*q); uleb(o, *i as u64); }
            Ins::Table(l, d) => { o.push(op::BR_TABLE); uleb(o, l.len() as u64); for t in l.iter() { uleb(o, *t as u64); } uleb(o, *d as u64); }
            Ins::Mem(q, a, f) | Ins::List(q, a, f) => { o.push(*q); uleb(o, *a as u64); uleb(o, *f as u64); }
            Ins::I32(v) => { o.push(op::I32_CONST); sleb(o, *v as i64); } Ins::I64(v) => { o.push(op::I64_CONST); sleb(o, *v); }
            Ins::F32(b) => { o.push(op::F32_CONST); o.extend(b); } Ins::F64(b) => { o.push(op::F64_CONST); o.extend(b); }
            Ins::SelectT(t) => { o.push(op::SELECT_T); uleb(o, t.len() as u64); o.extend(t.iter()); }
            Ins::Pre(q, s, b) => { o.push(*q); uleb(o, *s as u64); o.extend(b.iter()); }
        }
    }
}

/// A piece of code being written: one method for each kind of instruction, to be chained.
#[derive(Clone, Default, Debug)]
pub struct Asm(pub Vec<Ins>);
impl Asm {
    pub fn new() -> Self { Asm(vec![]) }
    pub fn ins(&mut self, i: Ins) -> &mut Self { self.0.push(i); self }
    pub fn add(&mut self, c: &[Ins]) -> &mut Self { self.0.extend_from_slice(c); self }
    pub fn op(&mut self, q: u8) -> &mut Self { self.ins(Ins::Op(q)) }
    pub fn ops(&mut self, q: &[u8]) -> &mut Self { self.0.extend(q.iter().map(|q| Ins::Op(*q))); self }
    pub fn c32(&mut self, v: i32) -> &mut Self { self.ins(Ins::I32(v)) }
    pub fn c64(&mut self, v: u64) -> &mut Self { self.ins(Ins::I64(v as i64)) }
    pub fn get(&mut self, l: u32) -> &mut Self { self.ins(Ins::Idx(op::LOCAL_GET, l)) }
    pub fn set(&mut self, l: u32) -> &mut Self { self.ins(Ins::Idx(op::LOCAL_SET, l)) }
    pub fn tee(&mut self, l: u32) -> &mut Self { self.ins(Ins::Idx(op::LOCAL_TEE, l)) }
    pub fn gget(&mut self, g: u32) -> &mut Self { self.ins(Ins::Idx(op::GLOBAL_GET, g)) }
    pub fn gset(&mut self, g: u32) -> &mut Self { self.ins(Ins::Idx(op::GLOBAL_SET, g)) }
    pub fn call(&mut self, f: u32) -> &mut Self { self.ins(Ins::Idx(op::CALL, f)) }
    pub fn mem(&mut self, q: u8, offset: u32) -> &mut Self { self.ins(Ins::Mem(q, 0, offset)) }
    pub fn block(&mut self) -> &mut Self { self.ins(Ins::Block(op::BLOCK, VOID)) }
    pub fn lop(&mut self) -> &mut Self { self.ins(Ins::Block(op::LOOP, VOID)) }
    pub fn iff(&mut self) -> &mut Self { self.ins(Ins::Block(op::IF, VOID)) }
    pub fn els(&mut self) -> &mut Self { self.op(op::ELSE) }
    pub fn end(&mut self) -> &mut Self { self.op(op::END) }
    pub fn br(&mut self, l: u32) -> &mut Self { self.ins(Ins::Idx(op::BR, l)) }
    pub fn br_if(&mut self, l: u32) -> &mut Self { self.ins(Ins::Idx(op::BR_IF, l)) }
    pub fn ret(&mut self) -> &mut Self { self.op(op::RETURN) }
    pub fn mark(&mut self, name: &'static str) -> &mut Self { self.ins(Ins::Mark(name, [].into())) }
    /// The encoding of all instructions, appended.
    pub fn emit(&self, o: &mut Vec<u8>) { for i in &self.0 { i.emit(o); } }
}

/// Appends an unsigned LEB128 number.
pub fn uleb(o: &mut Vec<u8>, mut n: u64) { loop { let b = (n & 127) as u8; n >>= 7; if n == 0 { o.push(b); return; } o.push(b | 128); } }
/// Appends a signed LEB128 number.
pub fn sleb(o: &mut Vec<u8>, mut n: i64) {
    loop { let b = (n & 127) as u8; n >>= 7; if (n == 0 && b & 64 == 0) || (n == -1 && b & 64 != 0) { o.push(b); return; } o.push(b | 128); }
}
/// The declaration of a function's locals: runs of the same type.
pub fn locals(o: &mut Vec<u8>, types: &[u8]) {
    let mut runs: Vec<(u64, u8)> = vec![]; for &t in types { match runs.last_mut() { Some(r) if r.1 == t => r.0 += 1, _ => runs.push((1, t)) } }
    uleb(o, runs.len() as u64); for (n, t) in runs { uleb(o, n); o.push(t); }
}

pub struct Code { pub locals: Vec<u8>, pub code: Vec<Ins> }
#[derive(Default)]
pub struct Module {
    /// parameters and results
    pub types: Vec<(Vec<u8>, Vec<u8>)>,
    /// function imports: module, name, type
    pub imports: Vec<(String, String, u32)>,
    /// the types of the module's own functions
    pub funcs: Vec<u32>,
    /// name, kind, index
    pub exports: Vec<(String, u8, u32)>,
    pub codes: Vec<Code>,
    /// numbers of the sections this reader does not know
    pub other: Vec<u8>,
}

/// More locals than any browser takes: a kernel that declares them is broken.
const MAX_LOCALS: u32 = 1_000_000;

struct Reader<'a> { u: &'a [u8], p: usize, bodies: bool }
impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, String> { let b = *self.u.get(self.p).ok_or("the kernel ends too early")?; self.p += 1; Ok(b) }
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let e = self.p.checked_add(n).filter(|e| *e <= self.u.len()).ok_or("the kernel ends too early")?; let s = &self.u[self.p..e]; self.p = e; Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let (mut r, mut s) = (0u64, 0);
        loop {
            let b = self.byte()?; if s > 28 { if b > 15 { return Err("a number is too large".into()); } } r |= ((b & 127) as u64) << s; s += 7;
            if b & 128 == 0 { return Ok(r as u32); }
        }
    }
    fn signed(&mut self) -> Result<i64, String> {
        let (mut r, mut s) = (0i64, 0);
        loop {
            let b = self.byte()?; if s > 63 { return Err("a number is too large".into()); } r |= ((b & 127) as i64) << s; s += 7;
            if b & 128 == 0 { return Ok(if s < 64 && b & 64 != 0 { r | -1i64 << s } else { r }); }
        }
    }
    fn name(&mut self) -> Result<String, String> { let n = self.u32()? as usize; Ok(String::from_utf8_lossy(self.take(n)?).into_owned()) }
    fn types(&mut self) -> Result<Vec<u8>, String> { let n = self.u32()? as usize; Ok(self.take(n)?.to_vec()) }

    fn section(&mut self, id: u8, m: &mut Module) -> Result<(), String> {
        match id {
            1 => for _ in 0..self.u32()? { self.byte()?; let a = self.types()?; let r = self.types()?; m.types.push((a, r)); },
            2 => for _ in 0..self.u32()? {
                let (a, b) = (self.name()?, self.name()?);
                match self.byte()? {
                    0 => { let t = self.u32()?; m.imports.push((a, b, t)); } 2 => { let f = self.byte()?; self.u32()?; if f & 1 != 0 { self.u32()?; } }
                    k => return Err(format!("import kind {k}"))
                }
            },
            3 => for _ in 0..self.u32()? { let t = self.u32()?; m.funcs.push(t); },
            7 => for _ in 0..self.u32()? { let n = self.name()?; let k = self.byte()?; let i = self.u32()?; m.exports.push((n, k, i)); },
            10 if self.bodies => for _ in 0..self.u32()? {
                let end = self.u32()? as usize + self.p; let mut locals = vec![];
                for _ in 0..self.u32()? {
                    let (c, t) = (self.u32()?, self.byte()?); if c > MAX_LOCALS || locals.len() as u32 > MAX_LOCALS { return Err("too many locals".into()); }
                    locals.resize(locals.len() + c as usize, t);
                }
                let mut code = vec![]; while self.p < end { code.push(self.ins()?); } m.codes.push(Code { locals, code });
            },
            0 | 10 => {}
            _ => m.other.push(id),
        }
        Ok(())
    }
    fn ins(&mut self) -> Result<Ins, String> {
        let q = self.byte()?;
        Ok(match q {
            op::BLOCK | op::LOOP | op::IF => {
                let t = self.byte()?; if t == VOID || t >= 0x7b { Ins::Block(q, t) } else { self.p -= 1; Ins::BlockT(q, self.signed()?) }
            }
            op::BR | op::BR_IF | op::CALL | op::LOCAL_GET..=op::GLOBAL_SET => Ins::Idx(q, self.u32()?),
            op::BR_TABLE => { let n = self.u32()?; let mut l = vec![]; for _ in 0..n { l.push(self.u32()?); } Ins::Table(l.into(), self.u32()?) }
            op::I32_LOAD..=op::I64_STORE32 => { let a = self.u32()?; Ins::Mem(q, a, self.u32()?) }
            op::MEMORY_SIZE | op::MEMORY_GROW => { self.byte()?; Ins::Op(q) }
            op::I32_CONST => Ins::I32(self.signed()? as i32), op::I64_CONST => Ins::I64(self.signed()?),
            op::F32_CONST => Ins::F32(self.take(4)?.try_into().unwrap()), op::F64_CONST => Ins::F64(self.take(8)?.try_into().unwrap()),
            op::SELECT_T => Ins::SelectT(self.types()?.into()),
            op::PREFIX_FC => {
                let s = self.u32()?; let n = match s { op::MEMORY_COPY => 2, op::MEMORY_FILL => 1, 0..=7 => 0, _ => return Err(format!("bulk {s}")) };
                Ins::Pre(q, s, self.take(n)?.into())
            }
            op::PREFIX_FD => {
                // loads and stores have an address, some also a lane; constants and shuffles 16 bytes; lane instructions one
                let s = self.u32()?; let from = self.p;
                match s {
                    0..=11 | 84..=93 => { self.u32()?; self.u32()?; if s <= 91 && s >= 84 { self.byte()?; } } 12 | 13 => { self.take(16)?; }
                    21..=34 => { self.byte()?; } _ => {}
                }
                Ins::Pre(q, s, self.u[from..self.p].into())
            }
            op::CALL_INDIRECT | 208..=210 => return Err(format!("opcode {q}")),
            _ => Ins::Op(q),
        })
    }
}

/// Reads the sections a kernel has.
pub fn parse(u: &[u8]) -> Result<Module, String> { read(u, true) }
fn read(u: &[u8], bodies: bool) -> Result<Module, String> {
    if !u.starts_with(b"\0asm\x01\0\0\0") { return Err("not a WebAssembly module".into()); }
    let mut r = Reader { u, p: 8, bodies }; let mut m = Module::default();
    while r.p < u.len() {
        let id = r.byte()?; let n = r.u32()? as usize; let end = r.p.checked_add(n).filter(|e| *e <= u.len()).ok_or("the kernel ends too early")?;
        r.section(id, &mut m)?; r.p = end;
    }
    Ok(m)
}

/// The result type of the exported function `run`, which has no parameters: `None`, `Some(I32)` or `Some(I64)`.
pub fn run_type(u: &[u8]) -> Result<Option<u8>, String> {
    let m = read(u, false)?; let f = m.exports.iter().find(|e| e.0 == "run" && e.1 == 0).ok_or("kernel type")?.2 as usize;
    let t = if f < m.imports.len() { m.imports[f].2 } else { *m.funcs.get(f - m.imports.len()).ok_or("kernel type")? };
    match m.types.get(t as usize) {
        Some((a, r)) if a.is_empty() => match r[..] { [] => Ok(None), [t @ (I32 | I64)] => Ok(Some(t)), _ => Err("kernel type".into()) },
        _ => Err("kernel type".into())
    }
}

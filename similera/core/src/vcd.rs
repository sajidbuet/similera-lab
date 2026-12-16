// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Own small VCD (value change dump) reader and writer. Reads $timescale, $scope, $var, scalar and vector changes (with x and z, also
// partly unknown vectors like b10xz); ignores reals and strings.
use crate::value4::{Bit4, V4};

#[derive(Clone, Debug)]
pub struct Var { pub name: String, pub width: u32, pub scope: String }

#[derive(Clone)]
pub struct Vcd {
    pub ps_per_unit: f64,
    pub vars: Vec<Var>,
    pub ch: Vec<Vec<(u64, V4)>>, // per variable: (time in units, value), in time order
    pub end_units: u64,
}

/// A vector value string (without the leading b). VCD rule: a value shorter than the width is extended on the left with 0 if its
/// leftmost digit is 0 or 1, with x if it is x, with z if it is z.
fn bits(b: &str, width: u32) -> V4 {
    let b = b.trim().to_ascii_lowercase();
    let w = width.clamp(1, 64) as usize;
    let mut v = V4::ZERO;
    let chars: Vec<char> = b.chars().collect();
    let ext = match chars.first() { Some('x') => Bit4::X, Some('z') => Bit4::Z, _ => Bit4::L };
    for i in 0..w {
        let bit = if i < chars.len() {
            match chars[chars.len() - 1 - i] { '1' => Bit4::H, '0' => Bit4::L, 'z' => Bit4::Z, _ => Bit4::X }
        } else { ext };
        v = v.with_bit(i as u8, bit);
    }
    v
}

pub fn parse(text: &str) -> Result<Vcd, String> {
    let mut vcd = Vcd::empty();
    feed(&mut vcd, &mut Reader::default(), text)?;
    if vcd.vars.is_empty() { return Err("no $var declarations found: not a VCD file?".into()); }
    Ok(vcd)
}

/// What the reader keeps between pieces of a VCD that is still being written (Board Simulation live mode): the identifier codes, the scope,
/// the current time and whether the definitions are done.
#[derive(Default)]
pub struct Reader { codes: std::collections::HashMap<String, Vec<usize>>, scope: Vec<String>, time: u64, defs_done: bool }

/// Reads one more piece of a VCD into `vcd`. Each piece must end at a line end and must not cut a `$...$end` block (live mode feeds the text up to
/// the last time stamp line, so every piece starts with `#`, except the first one that holds the header). Pieces fed one after the other give the
/// same result as `parse` of the whole text.
pub fn feed(vcd: &mut Vcd, rd: &mut Reader, text: &str) -> Result<(), String> {
    let Reader { codes, scope, time, defs_done } = rd;
    let mut toks = text.split_whitespace().peekable();
    while let Some(t) = toks.next() {
        if t.starts_with('$') {
            match t {
                "$timescale" => {
                    let mut s = String::new();
                    for x in toks.by_ref() { if x == "$end" { break; } s.push_str(x); }
                    let num: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
                    let unit = s[num.len()..].to_ascii_lowercase();
                    let n: f64 = num.parse().unwrap_or(1.0);
                    let u = match unit.as_str() { "fs" => 0.001, "ps" => 1.0, "ns" => 1000.0, "us" => 1e6, "ms" => 1e9, "s" => 1e12, _ => return Err(format!("unknown timescale unit '{unit}'")) };
                    vcd.ps_per_unit = n * u;
                }
                "$scope" => { let mut v = vec![]; for x in toks.by_ref() { if x == "$end" { break; } v.push(x); } if v.len() >= 2 { scope.push(v[1].to_string()); } }
                "$upscope" => { for x in toks.by_ref() { if x == "$end" { break; } } scope.pop(); }
                "$var" => {
                    let mut v = vec![]; for x in toks.by_ref() { if x == "$end" { break; } v.push(x); }
                    if v.len() >= 4 {
                        let width: u32 = v[1].parse().unwrap_or(1);
                        let name = v[3].to_string();
                        let idx = vcd.vars.len();
                        vcd.vars.push(Var { name, width, scope: scope.join(".") });
                        vcd.ch.push(vec![]);
                        codes.entry(v[2].to_string()).or_default().push(idx);
                    }
                }
                "$enddefinitions" => { for x in toks.by_ref() { if x == "$end" { break; } } *defs_done = true; }
                "$comment" | "$date" | "$version" => { for x in toks.by_ref() { if x == "$end" { break; } } }
                _ => {} // $dumpvars, $dumpall, $end ...
            }
            continue;
        }
        if !*defs_done { continue; }
        if let Some(n) = t.strip_prefix('#') { *time = n.parse().map_err(|_| format!("bad time stamp {t}"))?; vcd.end_units = vcd.end_units.max(*time); continue; }
        let time = *time;
        let first = t.as_bytes()[0];
        match first {
            b'b' | b'B' => { let code = toks.next().ok_or("vector value without identifier")?; if let Some(ix) = codes.get(code) { for &i in ix { let w = vcd.vars[i].width; vcd.ch[i].push((time, bits(&t[1..], w))); } } }
            b'r' | b'R' | b's' | b'S' => { toks.next(); }
            b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' => { if let Some(ix) = codes.get(&t[1..]) { for &i in ix { vcd.ch[i].push((time, V4::from_bit(match first { b'0' => Bit4::L, b'1' => Bit4::H, b'z' | b'Z' => Bit4::Z, _ => Bit4::X }))); } } }
            _ => {}
        }
    }
    Ok(())
}

impl Vcd {
    /// A VCD with nothing read yet (1 ns units until a `$timescale` says otherwise).
    pub fn empty() -> Vcd { Vcd { ps_per_unit: 1000.0, vars: vec![], ch: vec![], end_units: 0 } }
    pub fn end_ns(&self) -> f64 { self.end_units as f64 * self.ps_per_unit / 1000.0 }

    /// A grid (ns, integer >= 1) fine enough for the closest pair of changes among `vars`, limited to `max_steps` steps.
    pub fn suggest_grid(&self, vars: &[usize], max_steps: usize) -> u32 {
        let mut times: Vec<u64> = vars.iter().flat_map(|&v| self.ch[v].iter().map(|c| c.0)).collect();
        times.sort_unstable(); times.dedup();
        let mut min_d = u64::MAX;
        for w in times.windows(2) { min_d = min_d.min(w[1] - w[0]); }
        let mut g = if min_d == u64::MAX { 1.0 } else { (min_d as f64 * self.ps_per_unit / 1000.0).floor().max(1.0) };
        // use a divisor-friendly step: round down to 1, 2, 5 x 10^n
        let p = 10f64.powf(g.log10().floor()); let m = g / p; g = p * if m >= 5.0 { 5.0 } else if m >= 2.0 { 2.0 } else { 1.0 };
        let end = self.end_ns().max(1.0);
        while end / g > max_steps as f64 { g *= 2.0; }
        g as u32
    }

    /// Value of variable `v` at the start of each of `steps` steps of `grid_ns`; all X before its first change.
    pub fn sample(&self, v: usize, grid_ns: u32, steps: usize) -> Vec<V4> {
        let ch = &self.ch[v];
        let mut out = Vec::with_capacity(steps);
        let w = self.vars[v].width.clamp(1, 63) as u8;
        let mut k = 0usize; let mut cur = V4::all_x(w);
        for i in 0..steps {
            let t = ((i as f64 * grid_ns as f64) * 1000.0 / self.ps_per_unit + 1e-6).floor() as u64;
            while k < ch.len() && ch[k].0 <= t { cur = ch[k].1; k += 1; }
            out.push(cur);
        }
        out
    }

    /// Value of variable `v` at time `t_ns`: the last change at or before it (all X before the first change).
    pub fn value_at(&self, v: usize, t_ns: f64) -> V4 {
        let ch = &self.ch[v];
        let t = ((t_ns * 1000.0 / self.ps_per_unit) + 1e-6).floor();
        let t = if t < 0.0 { return V4::all_x(self.vars[v].width.clamp(1, 63) as u8) } else { t as u64 };
        let k = ch.partition_point(|c| c.0 <= t);
        if k == 0 { V4::all_x(self.vars[v].width.clamp(1, 63) as u8) } else { ch[k - 1].1 }
    }

    pub fn find(&self, name: &str, scope_hint: Option<&str>) -> Option<usize> {
        self.vars.iter().position(|v| v.name == name && scope_hint.map_or(true, |s| v.scope.ends_with(s)))
    }
}

fn id_of(mut n: usize) -> String {
    let mut s = String::new();
    loop { s.push((33 + (n % 94) as u8) as char); n /= 94; if n == 0 { break; } }
    s
}

/// Vector text of a value: full width, leading zeros dropped, leading repeated x or z collapsed to one digit (both allowed by the VCD rule).
pub fn vec_text(v: V4, width: u8) -> String {
    let full: Vec<char> = (0..width).rev().map(|i| v.bit(i).ch().to_ascii_lowercase()).collect();
    let mut s: &[char] = &full;
    match s.first() {
        // a leading 0 may be dropped only while the digit after it is 0 or 1: dropping the zero in front of an x or z would turn the
        // left extension of the value into x or z when it is read back
        Some('0') => { while s.len() > 1 && s[0] == '0' && (s[1] == '0' || s[1] == '1') { s = &s[1..]; } }
        Some(&c) if c == 'x' || c == 'z' => { while s.len() > 1 && s[0] == c && s[1] == c { s = &s[1..]; } }
        _ => {}
    }
    s.iter().collect()
}

/// (name, width, values per step) -> VCD text with a 1 ns timescale; unknown values are written as x, high impedance as z.
pub fn write(sigs: &[(String, u8, Vec<V4>)], grid_ns: u32, end_ns: u32) -> String {
    let mut s = String::from("$date SIMILERA waveform editor $end\n$version SIMILERA GUI polish prototype $end\n$timescale 1ns $end\n$scope module similera $end\n");
    for (i, (n, w, _)) in sigs.iter().enumerate() { s.push_str(&format!("$var wire {} {} {} $end\n", w, id_of(i), n)); }
    s.push_str("$upscope $end\n$enddefinitions $end\n");
    let steps = sigs.iter().map(|x| x.2.len()).max().unwrap_or(0);
    let fmt = |w: u8, v: V4, id: &str| -> String {
        if w == 1 { format!("{}{}\n", v.bit(0).ch().to_ascii_lowercase(), id) }
        else { format!("b{} {}\n", vec_text(v, w), id) }
    };
    let mut prev: Vec<Option<V4>> = vec![None; sigs.len()];
    for k in 0..steps {
        let mut block = String::new();
        for (i, (_, w, v)) in sigs.iter().enumerate() {
            let x = v.get(k).copied().unwrap_or(V4::all_x(*w));
            if prev[i] != Some(x) { block.push_str(&fmt(*w, x, &id_of(i))); prev[i] = Some(x); }
        }
        if !block.is_empty() { s.push_str(&format!("#{}\n{}", k as u32 * grid_ns, block)); }
    }
    s.push_str(&format!("#{}\n", end_ns));
    s
}

/// The part of a VCD from `from_ns` to `to_ns` as a VCD of its own (report 63 section 3.6): the same header, the values at `from_ns` at its
/// time 0, then the changes up to `to_ns` with their times less `from_ns`, and an end stamp at `to_ns - from_ns`.
pub fn window(text: &str, from_ns: u64, to_ns: u64) -> Result<String, String> {
    let end_defs = text.find("$enddefinitions").ok_or("no $enddefinitions: not a VCD file?")?;
    let after = end_defs + "$enddefinitions".len();
    let hdr_end = text[after..].find("$end").map(|i| after + i + 4).ok_or("no $end after $enddefinitions")?;
    let head = parse(&text[..hdr_end])?;
    let ps = head.ps_per_unit.max(1e-9);
    let (from, to) = ((from_ns as f64 * 1000.0 / ps).round() as u64, (to_ns.max(from_ns) as f64 * 1000.0 / ps).round() as u64);
    let mut out = String::from(text[..hdr_end].trim_end());
    out.push('\n');
    let mut order: Vec<String> = vec![];
    let mut last: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut started = false;
    let mut body = String::new();
    let start = |out: &mut String, order: &[String], last: &std::collections::HashMap<String, String>| {
        out.push_str("#0\n$dumpvars\n");
        for id in order { out.push_str(&last[id]); out.push('\n'); }
        out.push_str("$end\n");
    };
    let mut toks = text[hdr_end..].split_whitespace();
    while let Some(t) = toks.next() {
        if let Some(n) = t.strip_prefix('#') {
            let Ok(now) = n.parse::<u64>() else { continue };
            if now > to { break; }
            if now >= from && !started { start(&mut out, &order, &last); started = true; }
            if started && now > from { body.push_str(&format!("#{}\n", now - from)); }
            continue;
        }
        if t.starts_with('$') {
            if t == "$comment" { for x in toks.by_ref() { if x == "$end" { break; } } }
            continue;
        }
        let (id, line) = match t.as_bytes()[0] {
            b'b' | b'B' | b'r' | b'R' => { let Some(id) = toks.next() else { break }; (id.to_string(), format!("{t} {id}")) }
            _ => (t[1..].to_string(), t.to_string()),
        };
        if !last.contains_key(&id) { order.push(id.clone()); }
        last.insert(id, line.clone());
        if started { body.push_str(&line); body.push('\n'); }
    }
    if !started { start(&mut out, &order, &last); }
    out.push_str(&body);
    out.push_str(&format!("#{}\n", to - from));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(v: u64, w: u8) -> V4 { V4::known(v, w) }

    #[test]
    fn a_window_keeps_the_levels_at_its_start_and_shifts_the_times() {
        let t = "$timescale 1ps $end\n$scope module tb $end\n$var wire 1 ! a $end\n$var wire 4 \" q [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\n$dumpvars\n0!\nb0 \"\n$end\n#5000\n1!\n#12000\nb11 \"\n#20000\n0!\n#30000\n1!\n";
        let w = window(t, 10, 25).unwrap();
        let v = parse(&w).unwrap();
        assert_eq!(v.ps_per_unit, 1.0, "{w}");
        // a = 1 at the start (from 5 ns), falls at 20 ns (10 ns into the window); q = 3 from 12 ns (2 ns in)
        assert_eq!(v.ch[0], vec![(0, V4::known(1, 1)), (10_000, V4::known(0, 1))], "{w}");
        assert_eq!(v.ch[1], vec![(0, V4::known(0, 4)), (2_000, V4::known(3, 4))], "{w}");
        assert_eq!(v.end_units, 15_000, "{w}");
    }

    #[test]
    fn write_then_parse_round_trips() {
        let sigs = vec![("clk".to_string(), 1u8, vec![k(0, 1), k(1, 1), k(0, 1), k(1, 1), k(0, 1), k(1, 1)]), ("cnt".to_string(), 4u8, vec![k(0, 4), k(0, 4), k(1, 4), k(1, 4), k(2, 4), V4::all_x(4)])];
        let text = write(&sigs, 10, 60);
        let v = parse(&text).unwrap();
        assert_eq!(v.vars.len(), 2);
        assert_eq!(v.vars[1].width, 4);
        assert_eq!(v.sample(0, 10, 6), sigs[0].2);
        assert_eq!(v.sample(1, 10, 6), sigs[1].2);
        assert_eq!(v.suggest_grid(&[0, 1], 4000), 10);
    }

    #[test]
    fn x_z_and_partial_vectors_round_trip() {
        let part = V4::from_bits(&[Bit4::Z, Bit4::X, Bit4::H, Bit4::L]); // bit0=Z bit1=X bit2=1 bit3=0 -> 01XZ
        assert_eq!(part.to_bin(4), "01XZ");
        let sigs = vec![
            ("s".to_string(), 1u8, vec![k(0, 1), V4::all_x(1), V4::all_z(1), k(1, 1)]),
            ("b".to_string(), 4u8, vec![k(5, 4), part, V4::all_z(4), V4::all_x(4)]),
            ("w".to_string(), 8u8, vec![k(0, 8), V4 { v: 0x05, x: 0xF0, z: 0 }, V4 { v: 0x0A, x: 0, z: 0xF0 }, k(0xFF, 8)]),
        ];
        let text = write(&sigs, 5, 20);
        assert!(text.contains("b1xz "), "partial vector written as 1xz (leading zero dropped):\n{text}");
        assert!(text.contains("bz ") && text.contains("bx "), "all-z and all-x collapse to one digit:\n{text}");
        let v = parse(&text).unwrap();
        for (i, s) in sigs.iter().enumerate() { assert_eq!(v.sample(i, 5, 4), s.2, "signal {}", s.0); }
    }

    #[test]
    fn vector_extension_rule() {
        assert_eq!(bits("1", 4), V4::known(1, 4));
        assert_eq!(bits("x", 4), V4::all_x(4));
        assert_eq!(bits("z", 3), V4::all_z(3));
        assert_eq!(bits("x1", 4).to_bin(4), "XXX1");
        assert_eq!(bits("10xz", 4).to_bin(4), "10XZ");
        assert_eq!(bits("0X1", 4).to_bin(4), "00X1");
    }

    #[test]
    fn vec_text_trims() {
        assert_eq!(vec_text(k(0, 8), 8), "0");
        assert_eq!(vec_text(k(5, 8), 8), "101");
        assert_eq!(vec_text(V4::all_x(8), 8), "x");
        assert_eq!(vec_text(V4::all_z(8), 8), "z");
        assert_eq!(vec_text(V4 { v: 1, x: 0b110, z: 0 }, 3), "x1");
        // zeros in front of an x or z stay (one of them): "00x0" -> "0x0", never "x0"
        assert_eq!(vec_text(V4 { v: 0, x: 0b0010, z: 0 }, 4), "0x0");
        assert_eq!(vec_text(V4 { v: 0, x: 0, z: 0b0001 }, 4), "0z");
        assert_eq!(vec_text(V4 { v: 0b0010, x: 0, z: 0b0001 }, 4), "1z");
        // and the round trip of such values through write and parse
        let odd = vec![V4 { v: 0, x: 0b0010, z: 0 }, V4 { v: 0, x: 0, z: 0b0001 }, V4 { v: 0b0010, x: 0, z: 0b0001 }, V4 { v: 0b0001, x: 0b1000, z: 0 }];
        let text = write(&[("b".to_string(), 4, odd.clone())], 10, 40);
        assert_eq!(parse(&text).unwrap().sample(0, 10, 4), odd, "{text}");
    }

    #[test]
    fn icarus_style_dump() {
        let t = "$timescale 1ps $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$var reg 4 \" q [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\n$dumpvars\n0!\nb0000 \"\n$end\n#5000\n1!\n#10000\n0!\nb0001 \"\n";
        let v = parse(t).unwrap();
        assert_eq!(v.ps_per_unit, 1.0);
        assert_eq!(v.sample(1, 5, 3), vec![k(0, 4), k(0, 4), k(1, 4)]); // 5 ns steps: change at 10000 ps = step 2
    }

    #[test]
    fn icarus_x_z_dump() {
        let t = "$timescale 1ns $end\n$scope module tb $end\n$var wire 4 ! y [3:0] $end\n$var wire 1 \" e $end\n$upscope $end\n$enddefinitions $end\n#0\n$dumpvars\nbxxxx !\nx\"\n$end\n#10\nbzzzz !\n1\"\n#20\nb1x0z !\n";
        let v = parse(t).unwrap();
        assert_eq!(v.sample(0, 10, 3), vec![V4::all_x(4), V4::all_z(4), V4::from_bits(&[Bit4::Z, Bit4::L, Bit4::X, Bit4::H])]);
        assert_eq!(v.sample(1, 10, 3), vec![V4::all_x(1), k(1, 1), k(1, 1)]);
    }

    /// Live mode reads the VCD in pieces cut before each time stamp line; the pieces give the same changes as the whole text.
    #[test]
    fn pieces_cut_at_time_stamps_read_like_the_whole_text() {
        let t = "$timescale 1ps $end\n$scope module tb $end\n$var wire 1 ! clk $end\n$var reg 4 \" q [3:0] $end\n$upscope $end\n$enddefinitions $end\n#0\n$dumpvars\n0!\nb0000 \"\n$end\n#5000\n1!\n#10000\n0!\nb0001 \"\n#15000\n1!\nbx \"\n#20000\n";
        let whole = parse(t).unwrap();
        let (mut v, mut rd) = (Vcd::empty(), Reader::default());
        let mut rest = t;
        while let Some(cut) = rest.get(1..).and_then(|s| s.find("\n#")).map(|c| c + 1) {
            feed(&mut v, &mut rd, &rest[..cut]).unwrap();
            rest = &rest[cut..];
        }
        feed(&mut v, &mut rd, rest).unwrap();
        assert_eq!((v.ps_per_unit, v.vars.len(), v.end_units), (whole.ps_per_unit, whole.vars.len(), whole.end_units));
        assert_eq!(v.ch, whole.ch);
        assert_eq!(v.end_units, 20000);
    }
}

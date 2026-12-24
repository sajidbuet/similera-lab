// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// G-04 (report 64): SystemVerilog enum names for the waveform. Icarus writes an enum-typed signal to the VCD as a plain vector, and the Yosys netlist
// that SIMILERA reads (read_slang) keeps no enum names (probe 2026-12-08: no enum attribute in `write_json` after `read_slang; proc`; Yosys's own
// `read_verilog -sv` does attach `enum_value_*` to typedef enums, but not to anonymous ones nor to testbench signals). So the names come from the
// sources themselves: a scan of `typedef enum`, anonymous `enum {...} x;` and the declarations that use the types, per module, plus the instance
// names of each module so a VCD scope (`tb.dut.u_ctrl`) can be traced to its module. A scan, not a parser: macros, `generate` and packages imported
// with wildcards are only partly followed; what is not recognised simply shows as a number.
use std::collections::HashMap;
use std::sync::Arc;

/// Value -> name of one enum type, in declaration order.
pub type Table = Vec<(u64, String)>;

#[derive(Clone, Debug, Default)]
pub struct EnumInfo {
    /// module -> signal -> names of its values
    vars: HashMap<String, HashMap<String, Arc<Table>>>,
    /// module -> (instance name, module of the instance)
    insts: HashMap<String, Vec<(String, String)>>,
}

fn is_ident_char(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '$' }

/// Splits text into identifiers, numbers (with `'` literals kept whole) and single punctuation characters.
fn tokens(t: &str) -> Vec<String> {
    let cs: Vec<char> = t.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() { i += 1; continue; }
        if c.is_ascii_alphabetic() || c == '_' || c == '\\' {
            let s = i; i += 1;
            while i < cs.len() && is_ident_char(cs[i]) { i += 1; }
            // a package scope `pkg::name` stays one token, so the type name can be taken from its end
            while i + 1 < cs.len() && cs[i] == ':' && cs[i + 1] == ':' { i += 2; while i < cs.len() && is_ident_char(cs[i]) { i += 1; } }
            out.push(cs[s..i].iter().collect());
        } else if c.is_ascii_digit() || c == '\'' {
            let s = i; i += 1;
            while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '\'' || cs[i] == '_') { i += 1; }
            out.push(cs[s..i].iter().collect());
        } else { out.push(c.to_string()); i += 1; }
    }
    out
}

/// `5`, `3'd4`, `2'b10`, `'h1F`, `8'hff` -> value
fn number(s: &str) -> Option<u64> {
    let s = s.replace('_', "");
    match s.find('\'') {
        None => s.parse().ok(),
        Some(p) => {
            let rest = s[p + 1..].trim_start_matches(['s', 'S']);
            let (radix, digits) = match rest.chars().next()? { 'd' | 'D' => (10, &rest[1..]), 'h' | 'H' => (16, &rest[1..]), 'b' | 'B' => (2, &rest[1..]), 'o' | 'O' => (8, &rest[1..]), _ => (10, rest) };
            u64::from_str_radix(digits, radix).ok()
        }
    }
}

/// Reads `{ A, B = 4, C }` starting at the `{` token; returns the table and the index after `}`.
fn items(tk: &[String], open: usize) -> Option<(Table, usize)> {
    let mut i = open + 1;
    let mut t = Table::new();
    let mut next = 0u64;
    while i < tk.len() && tk[i] != "}" {
        let name = tk[i].clone();
        if !name.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') { return None; }
        i += 1;
        let mut val = next;
        if i < tk.len() && tk[i] == "=" { val = number(tk.get(i + 1)?)?; i += 2; }
        t.push((val, name));
        next = val + 1;
        if i < tk.len() && tk[i] == "," { i += 1; }
    }
    if i >= tk.len() || t.is_empty() { return None; }
    Some((t, i + 1))
}

/// After a type, the declared names: `a, b = 0, c [3:0];` -> a, b, c (stops at `;`, `)` or a `,` followed by a keyword or another type).
fn declared(tk: &[String], mut i: usize, stop_words: &[&str]) -> Vec<String> {
    let mut out = vec![];
    // a packed range after the type (`st_t [1:0] x` is an array of enums: still named per element, skipped here)
    loop {
        let Some(name) = tk.get(i) else { break };
        if !name.chars().next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_') || stop_words.contains(&name.as_str()) { break; }
        out.push(name.clone());
        i += 1;
        // skip an unpacked range or an initial value up to the next `,` / `;` / `)` at depth 0
        let mut depth = 0i32;
        while let Some(t) = tk.get(i) {
            match t.as_str() { "(" | "[" | "{" => depth += 1, ")" | "]" | "}" if depth > 0 => depth -= 1, "," | ";" | ")" if depth == 0 => break, _ => {} }
            i += 1;
        }
        if tk.get(i).map(|s| s.as_str()) != Some(",") { break; }
        i += 1;
    }
    out
}

const KEYWORDS: &[&str] = &["input", "output", "inout", "logic", "wire", "reg", "bit", "int", "integer", "var", "const", "parameter", "localparam", "signed", "unsigned", "typedef", "enum", "struct", "module", "endmodule", "always", "always_ff", "always_comb", "assign", "initial", "begin", "end"];

/// Scans the texts of all project sources (design and simulation, headers included).
pub fn scan(texts: &[&str]) -> EnumInfo {
    let mut info = EnumInfo::default();
    let cleaned: Vec<String> = texts.iter().map(|t| crate::simnet::strip_comments(t)).collect();
    let toks: Vec<Vec<String>> = cleaned.iter().map(|t| tokens(t)).collect();
    // pass 1: the typedef'd enums (anywhere: a header, a package, a module) and the module names
    let mut types: HashMap<String, Arc<Table>> = HashMap::new();
    let mut modules: Vec<String> = vec![];
    for tk in &toks {
        let mut i = 0;
        while i < tk.len() {
            if tk[i] == "typedef" && tk.get(i + 1).map(|s| s.as_str()) == Some("enum") {
                if let Some(o) = tk[i..].iter().position(|t| t == "{").map(|p| p + i) {
                    if let Some((t, after)) = items(tk, o) { if let Some(n) = tk.get(after) { types.insert(n.clone(), Arc::new(t)); } i = after; continue; }
                }
            }
            if (tk[i] == "module" || tk[i] == "interface") && i + 1 < tk.len() { modules.push(tk[i + 1].clone()); }
            i += 1;
        }
    }
    let short = |t: &str| t.rsplit("::").next().unwrap_or(t).to_string();
    let mut stop: Vec<&str> = KEYWORDS.to_vec();
    let type_names: Vec<String> = types.keys().cloned().collect();
    stop.extend(type_names.iter().map(|s| s.as_str()));
    // pass 2: per module, the enum-typed signals and the instances
    for tk in &toks {
        let mut i = 0;
        while i < tk.len() {
            if tk[i] != "module" { i += 1; continue; }
            let Some(m) = tk.get(i + 1).cloned() else { break };
            let end = tk[i..].iter().position(|t| t == "endmodule").map_or(tk.len(), |p| p + i);
            let body = &tk[i + 2..end];
            let vars = info.vars.entry(m.clone()).or_default();
            let insts = info.insts.entry(m.clone()).or_default();
            let mut j = 0;
            while j < body.len() {
                let t = &body[j];
                if t == "typedef" { j = body[j..].iter().position(|x| x == ";").map_or(body.len(), |p| p + j + 1); continue; }
                if t == "enum" {
                    if let Some(o) = body[j..].iter().position(|x| x == "{").map(|p| p + j) {
                        if let Some((tab, after)) = items(body, o) {
                            let tab = Arc::new(tab);
                            for n in declared(body, after, &stop) { vars.insert(n, tab.clone()); }
                            j = after; continue;
                        }
                    }
                }
                if let Some(tab) = types.get(&short(t)) {
                    // `st_t a, b;` / `output st_t state,`; a packed range right after the type makes it an array: not named
                    if body.get(j + 1).map(|s| s.as_str()) != Some("[") { for n in declared(body, j + 1, &stop) { vars.insert(n, tab.clone()); } }
                    j += 1; continue;
                }
                if modules.contains(t) && j > 0 && [";", "end", ")", "begin"].contains(&body[j - 1].as_str()) {
                    // `name #( ... ) inst (` or `name inst (`
                    let mut k = j + 1;
                    if body.get(k).map(|s| s.as_str()) == Some("#") { k += 1; if body.get(k).map(|s| s.as_str()) == Some("(") { let mut d = 0; while let Some(x) = body.get(k) { if x == "(" { d += 1 } else if x == ")" { d -= 1; if d == 0 { k += 1; break; } } k += 1; } } }
                    if let (Some(inst), Some(p)) = (body.get(k), body.get(k + 1)) { if p == "(" || p == "[" { insts.push((inst.clone(), t.clone())); } }
                }
                j += 1;
            }
            i = end + 1;
        }
    }
    info
}

impl EnumInfo {
    pub fn is_empty(&self) -> bool { self.vars.values().all(|v| v.is_empty()) }

    /// The module a VCD scope belongs to: the first part is a top-level module, each next part an instance in the previous one.
    pub fn module_of(&self, scope: &str) -> Option<String> {
        let mut parts = scope.split('.');
        let mut m = parts.next()?.to_string();
        if !self.vars.contains_key(&m) && !self.insts.contains_key(&m) { return None; }
        for p in parts {
            let next = self.insts.get(&m)?.iter().find(|(i, _)| i == p)?.1.clone();
            m = next;
        }
        Some(m)
    }

    /// N-09: every instance below `top` as (path from `top`, module), depth first, at most `max` entries and 12 levels deep
    /// (`tb_mini_cpu.dut`, `tb_mini_cpu.dut.u_ram` ...). `top` itself is the first entry.
    pub fn instance_paths(&self, top: &str, max: usize) -> Vec<(String, String)> {
        let mut out = vec![(top.to_string(), top.to_string())];
        let mut stack = vec![(top.to_string(), top.to_string(), 0usize)];
        while let Some((path, m, d)) = stack.pop() {
            if d >= 12 || out.len() >= max { continue; }
            for (inst, sub) in self.insts.get(&m).map(|v| v.as_slice()).unwrap_or(&[]).iter().rev() {
                let p = format!("{path}.{inst}");
                out.push((p.clone(), sub.clone()));
                stack.push((p, sub.clone(), d + 1));
            }
        }
        out
    }

    /// Names of the values of `name` in the VCD scope `scope`, if it is enum-typed.
    pub fn table(&self, scope: &str, name: &str) -> Option<Arc<Table>> {
        let m = self.module_of(scope)?;
        self.vars.get(&m)?.get(name).cloned()
    }
}

/// The name of `v` in `t`, if it has one.
pub fn label(t: &Table, v: u64) -> Option<&str> { t.iter().find(|(x, _)| *x == v).map(|(_, n)| n.as_str()) }

#[cfg(test)]
mod tests {
    use super::*;

    const FSM: &str = "typedef enum logic [1:0] {IDLE, RUN, DONE} st_t;\n\
        module fsm(input logic clk, rst, go, output st_t state_o, output logic busy);\n\
          st_t state, nxt;\n\
          enum logic [2:0] {A = 3'd1, B = 3'd4, C} local_e;  // C = 5\n\
          /* st_t not_this; */\n\
          always_ff @(posedge clk) if (rst) state <= IDLE; else state <= nxt;\n\
          assign state_o = state;\n\
        endmodule\n";
    const TB: &str = "module tb;\n logic clk, rst, go, busy; st_t seen;\n fsm #(.W(2)) dut (.clk(clk), .rst(rst), .go(go), .state_o(seen), .busy(busy));\nendmodule\n";

    #[test]
    fn typedef_and_anonymous_enums_are_found_per_module_with_their_values() {
        let e = scan(&[FSM, TB]);
        let t = e.table("fsm", "state").expect("state is st_t");
        assert_eq!(*t, vec![(0, "IDLE".to_string()), (1, "RUN".to_string()), (2, "DONE".to_string())]);
        assert!(e.table("fsm", "nxt").is_some() && e.table("fsm", "state_o").is_some(), "a list and a port");
        assert_eq!(*e.table("fsm", "local_e").unwrap(), vec![(1, "A".to_string()), (4, "B".to_string()), (5, "C".to_string())]);
        assert!(e.table("fsm", "not_this").is_none() && e.table("fsm", "busy").is_none());
        assert!(e.table("tb", "seen").is_some(), "the testbench's own enum signal");
    }

    #[test]
    fn a_vcd_scope_is_traced_through_instance_names_with_parameters() {
        let e = scan(&[FSM, TB]);
        assert_eq!(e.module_of("tb.dut").as_deref(), Some("fsm"));
        assert_eq!(label(&e.table("tb.dut", "state").unwrap(), 2), Some("DONE"));
        assert!(e.table("tb.nope", "state").is_none() && e.table("other", "state").is_none());
    }

    #[test]
    fn mini_cpu_state_names_come_from_its_sources() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-cpu");
        let texts: Vec<String> = crate::fsx::read_dir(&dir).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |x| x == "sv" || x == "svh")).map(|p| crate::fsx::read_to_string(p).unwrap()).collect();
        let e = scan(&texts.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let t = e.table("tb_mini_cpu.dut.u_ctrl", "state").expect("tb_mini_cpu -> dut (mini_cpu) -> u_ctrl (mini_ctrl)");
        assert_eq!(t.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), vec!["S_FETCH", "S_DECODE", "S_EXEC", "S_HALT"]);
    }

    #[test]
    fn numbers_in_every_literal_form() {
        assert_eq!(number("5"), Some(5));
        assert_eq!(number("3'd4"), Some(4));
        assert_eq!(number("2'b10"), Some(2));
        assert_eq!(number("'h1F"), Some(31));
        assert_eq!(number("8'shff"), Some(255));
        assert_eq!(number("4'b1_0_1_0"), Some(10));
    }
}

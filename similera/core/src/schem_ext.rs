// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// GS-6v, the rest of the full schematic viewer (spec 43, row GS-6v): the parts of `schem` that need no window and are easier to test on their own:
//   * construct names for cluster boxes, read from the project's source text (`always_ff @(posedge clk)`, `case (opcode)`, `assign y`);
//   * saved box positions (a box the user moved), per project, module and level, in `<project>/.similera/schem-<module>-<level>.json`;
//   * name matching between the schematic and the waveform (the hierarchy separator, bit ranges) for the cross-probing in both directions;
//   * the order of the boxes for keyboard navigation, and a size cap for the Yosys JSON.
// No GUI types.
#[cfg(test)] use crate::fsx::PathExt as _;
use crate::schem::{Detail, Graph, Node, NodeKind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ------------------------------------------------------------------------------------------------------------------ source text, construct names

/// The project's source files, read on demand and kept (a missing file is remembered too).
#[derive(Debug, Default)]
pub struct SrcCache { dir: PathBuf, files: Mutex<HashMap<String, Option<Arc<Vec<String>>>>> }

impl SrcCache {
    pub fn new(dir: &Path) -> SrcCache { SrcCache { dir: dir.to_path_buf(), files: Mutex::new(HashMap::new()) } }

    /// A cache that holds the given texts and reads nothing from disk (tests).
    pub fn from_texts(texts: &[(&str, &str)]) -> SrcCache {
        let c = SrcCache::default();
        for (n, t) in texts { c.files.lock().unwrap().insert((*n).to_string(), Some(Arc::new(t.lines().map(|l| l.to_string()).collect()))); }
        c
    }

    /// The lines of `file` (a name as the `src` attribute gives it, relative to the project folder); None when it cannot be read.
    pub fn lines(&self, file: &str) -> Option<Arc<Vec<String>>> {
        let mut m = self.files.lock().unwrap();
        if let Some(v) = m.get(file) { return v.clone(); }
        let p = Path::new(file);
        let full = if p.is_absolute() || self.dir.as_os_str().is_empty() { p.to_path_buf() } else { self.dir.join(p) };
        let v = crate::fsx::read(&full).ok().map(|b| Arc::new(String::from_utf8_lossy(&b).lines().map(|l| l.to_string()).collect::<Vec<String>>()));
        m.insert(file.to_string(), v.clone());
        v
    }
}

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}...", s.chars().take(n.saturating_sub(3)).collect::<String>()) }
}

fn collapse(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

fn strip_comment(l: &str) -> &str { match l.find("//") { Some(i) => &l[..i], None => l } }

fn first_word(t: &str) -> &str {
    let end = t.char_indices().find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '$')).map_or(t.len(), |(i, _)| i);
    &t[..end]
}

/// Text up to the first `begin`, `;` or the end of the line, from `t`.
fn head(t: &str) -> String {
    let low = t.to_ascii_lowercase();
    let mut end = t.len();
    for stop in [" begin", ";"] { if let Some(i) = low.find(stop) { end = end.min(i); } }
    collapse(&t[..end])
}

/// `case (expr)`: from the start of `t` to the parenthesis that closes the first `(`.
fn paren_head(t: &str) -> String {
    let Some(open) = t.find('(') else { return collapse(first_word(t)) };
    let mut depth = 0i32;
    for (i, c) in t.char_indices().skip_while(|(i, _)| *i < open) {
        if c == '(' { depth += 1; }
        if c == ')' { depth -= 1; if depth == 0 { return collapse(&t[..=i]); } }
    }
    collapse(t)
}

/// What the source range `first..=last` (1-based lines) starts with: the first line that is code decides. `always_ff @(posedge clk)`, `always_comb`,
/// `case (opcode)`, `generate for`, `assign y`, `if (en)`, `initial`, `function f`, or for a plain statement `acc <=` / `x =`. None when the range holds no
/// code (comments only, or outside the file).
pub fn construct_name(lines: &[String], first: u32, last: u32) -> Option<String> {
    let (a, b) = (first.max(1) as usize - 1, (last.max(first) as usize).min(lines.len()));
    for l in lines.get(a..b)? {
        let t = strip_comment(l).trim();
        if t.is_empty() || t.starts_with("/*") || t.starts_with('*') || t.starts_with("(*") || t == "begin" || t == "end" || t.starts_with("end ") { continue; }
        let w = first_word(t);
        let name = match w {
            "always_ff" | "always_comb" | "always_latch" | "always" => head(t),
            "case" | "casez" | "casex" => paren_head(t),
            "unique" | "priority" | "unique0" => { let rest = t[w.len()..].trim_start(); if first_word(rest).starts_with("case") { format!("{w} {}", paren_head(rest)) } else { paren_head(rest) } }
            "generate" => "generate".to_string(),
            "genvar" => "generate for".to_string(),
            "for" => format!("for {}", paren_head(&t[3..].trim_start()).trim_start_matches('(')).trim_end_matches(')').to_string(),
            "if" => paren_head(t),
            "assign" => {
                let rest = t[6..].trim_start();
                let rest = if let Some(r) = rest.strip_prefix('#') { r.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '(' || c == ')' || c == ' ').to_string() } else { rest.to_string() };
                let lhs = rest.split('=').next().unwrap_or("").trim();
                if lhs.is_empty() { "assign".to_string() } else { format!("assign {}", trunc(&collapse(lhs), 24)) }
            }
            "initial" | "final" => w.to_string(),
            "function" | "task" => { let rest = t[w.len()..].trim_start(); let nm: String = rest.split(|c: char| c == '(' || c == ';').next().unwrap_or("").split_whitespace().last().unwrap_or("").to_string(); if nm.is_empty() { w.to_string() } else { format!("{w} {nm}") } }
            _ => {
                let s = t.split(';').next().unwrap_or(t);
                if let Some(i) = s.find("<=") { format!("{} <=", trunc(collapse(&s[..i]).as_str(), 24)) }
                else if let Some(i) = s.find('=').filter(|&i| !s[i..].starts_with("==")) { format!("{} =", trunc(collapse(&s[..i]).as_str(), 24)) }
                else { trunc(&collapse(s), 24) }
            }
        };
        if name.is_empty() { continue; }
        return Some(trunc(&name, 34));
    }
    None
}

// ------------------------------------------------------------------------------------------------------------------ names: schematic <-> waveform

/// `acc[3:0]` -> `acc`, `data[8]` -> `data`, `x+` -> `x`: the net name without the bit range and the mark of a mixed edge.
pub fn net_base(name: &str) -> &str {
    let n = name.trim().trim_end_matches('+');
    match n.find('[') { Some(i) => n[..i].trim(), None => n }
}

fn comps(s: &str) -> Vec<&str> { s.split(|c| c == '.' || c == '/').filter(|c| !c.is_empty()).collect() }

/// True when two hierarchical names denote the same signal: equal, or one is the tail of the other (`acc` in a module against `dut.u_cpu.acc` in a
/// waveform; the hierarchy separators are `.` and `/`; bit ranges are ignored).
pub fn names_match(a: &str, b: &str) -> bool {
    let (a, b) = (comps(net_base(a)), comps(net_base(b)));
    if a.is_empty() || b.is_empty() { return false; }
    let (s, l) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    l[l.len() - s.len()..] == s[..]
}

fn is_anon(n: &str) -> bool { n.is_empty() || (n.starts_with('n') && n.len() > 1 && n[1..].chars().all(|c| c.is_ascii_digit())) || n.starts_with('$') }

/// The net and instance names that belong to a box: what its edges carry, its tags, its port or instance name. The signals to show in a waveform.
pub fn probe_names(g: &Graph, node: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut add = |s: &str| { let b = net_base(s).to_string(); if !is_anon(&b) && !out.contains(&b) && out.len() < 24 { out.push(b); } };
    let Some(n) = g.nodes.get(node) else { return out };
    match &n.kind { NodeKind::PortIn | NodeKind::PortOut => { if !n.label.ends_with("_*") { add(&n.label); } } _ => {} }
    for e in &g.edges { if e.from == node || e.to == node { add(&e.name); } }
    for t in &n.tags { add(t); }
    out
}

/// What `find_net` found: the boxes to select and the edge (the net) when the name is an edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetHit { pub nodes: Vec<usize>, pub edge: Option<usize> }

/// The edge whose net matches `name` (both ends become the hit), else a port or instance box of that name, else the boxes that carry the net as a tag.
pub fn find_net(g: &Graph, name: &str) -> Option<NetHit> {
    if let Some((i, e)) = g.edges.iter().enumerate().find(|(_, e)| names_match(&e.name, name)) { return Some(NetHit { nodes: vec![e.from, e.to], edge: Some(i) }); }
    let boxes: Vec<usize> = g.nodes.iter().filter(|n| matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut | NodeKind::Instance(_)) && names_match(&n.label, name)).map(|n| n.id).collect();
    if !boxes.is_empty() { return Some(NetHit { nodes: boxes, edge: None }); }
    let tagged: Vec<usize> = g.nodes.iter().filter(|n| n.tags.iter().any(|t| names_match(t, name))).map(|n| n.id).collect();
    if !tagged.is_empty() { return Some(NetHit { nodes: tagged, edge: None }); }
    None
}

/// The boxes in reading order (left to right, then top to bottom): the order of Tab and Shift+Tab.
pub fn layout_order(g: &Graph) -> Vec<usize> {
    let mut v: Vec<usize> = (0..g.nodes.len()).collect();
    v.sort_by_key(|&i| { let n = &g.nodes[i]; ((n.x / 10.0).round() as i64, n.y.round() as i64, i) });
    v
}

// ------------------------------------------------------------------------------------------------------------------ saved positions

const POS_VERSION: u64 = 1;

/// The boxes a user moved: key of a box -> its top-left corner. One file per module and level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Positions { pub module: String, pub level: String, pub pos: BTreeMap<String, (f32, f32)> }

/// A key of a box that survives a new layout and a new run: boxes of source lines by file, line and range (not by their text, which changes with the
/// construct names), ports by name, instances by their name.
pub fn node_key(n: &Node) -> String {
    let inst = if n.file.is_empty() { String::new() } else { n.label.split_once(": ").map(|x| x.0.to_string()).unwrap_or_default() };
    match &n.kind {
        NodeKind::PortIn => format!("in|{}", n.label),
        NodeKind::PortOut => format!("out|{}", n.label),
        NodeKind::Instance(_) => format!("inst|{}", n.label),
        _ if n.file.is_empty() => format!("nosrc|{}|{}", n.label, n.id),
        _ => format!("box|{}|{}|{}|{inst}", n.file, n.line, n.end),
    }
}

/// The name of a level in the file name.
pub fn level_name(d: Detail) -> &'static str { match d { Detail::Auto => "auto", Detail::Modules => "modules", Detail::Clusters => "clusters", Detail::Lines => "lines" } }

fn safe(s: &str) -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).take(80).collect() }

/// `<project>/.similera/schem-<module>-<level>.json`.
pub fn pos_path(dir: &Path, module: &str, level: &str) -> PathBuf { dir.join(".similera").join(format!("schem-{}-{}.json", safe(module), safe(level))) }

/// Reads the saved positions: an empty set when there is no file; an error text when the file is corrupt, made by a newer version, or for another
/// module or level (the caller ignores the file and tells the user).
pub fn load_positions(dir: &Path, module: &str, level: &str) -> Result<Positions, String> {
    let p = pos_path(dir, module, level);
    let empty = Positions { module: module.to_string(), level: level.to_string(), pos: BTreeMap::new() };
    let text = match crate::fsx::read_to_string(&p) { Ok(t) => t, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(empty), Err(e) => return Err(format!("{}: {e}", p.display())) };
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON ({e})", p.display()))?;
    let ver = v.get("version").and_then(|x| x.as_u64()).ok_or_else(|| format!("{} has no version", p.display()))?;
    if ver > POS_VERSION { return Err(format!("{} was made by a newer SIMILERA (version {ver})", p.display())); }
    if v.get("module").and_then(|x| x.as_str()) != Some(module) || v.get("level").and_then(|x| x.as_str()) != Some(level) { return Err(format!("{} belongs to another module or level", p.display())); }
    let mut out = empty;
    let m = v.get("positions").and_then(|x| x.as_object()).ok_or_else(|| format!("{} has no positions", p.display()))?;
    for (k, xy) in m {
        let (Some(x), Some(y)) = (xy.get(0).and_then(|a| a.as_f64()), xy.get(1).and_then(|a| a.as_f64())) else { continue };
        if x.is_finite() && y.is_finite() { out.pos.insert(k.clone(), (x as f32, y as f32)); }
    }
    Ok(out)
}

/// Writes the positions (an empty set removes the file).
pub fn save_positions(dir: &Path, p: &Positions) -> Result<(), String> {
    let path = pos_path(dir, &p.module, &p.level);
    if p.pos.is_empty() { let _ = crate::fsx::remove_file(&path); return Ok(()); }
    if let Some(d) = path.parent() { crate::fsx::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?; }
    let pos: serde_json::Map<String, Value> = p.pos.iter().map(|(k, (x, y))| (k.clone(), json!([(*x * 10.0).round() / 10.0, (*y * 10.0).round() / 10.0]))).collect();
    let doc = json!({ "version": POS_VERSION, "module": p.module, "level": p.level, "positions": pos });
    let tmp = path.with_extension("json.tmp");
    crate::fsx::write(&tmp, serde_json::to_string_pretty(&doc).unwrap_or_default()).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    crate::fsx::rename(&tmp, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The route of an edge whose boxes were moved: straight out of the right side of the source box and into the left side of the sink box, or over the
/// top when the sink lies to the left of the source.
fn route(g: &Graph, ei: usize) -> Vec<(f32, f32)> {
    let e = &g.edges[ei];
    let (a, b) = (&g.nodes[e.from], &g.nodes[e.to]);
    let s = (a.x + a.w, a.y + a.h / 2.0);
    let t = (b.x, b.y + b.h / 2.0);
    if t.0 >= s.0 + 8.0 { let mx = (s.0 + t.0) / 2.0; return vec![s, (mx, s.1), (mx, t.1), t]; }
    let top = a.y.min(b.y) - 16.0;
    vec![s, (s.0 + 14.0, s.1), (s.0 + 14.0, top), (t.0 - 14.0, top), (t.0 - 14.0, t.1), t]
}

/// Sets the bounds of the graph after boxes were moved.
pub fn update_bounds(g: &mut Graph) {
    let w = g.nodes.iter().map(|n| n.x + n.w).fold(0.0f32, f32::max);
    let h = g.nodes.iter().map(|n| n.y + n.h).fold(0.0f32, f32::max);
    let (ew, eh) = g.edges.iter().flat_map(|e| e.pts.iter()).fold((0.0f32, 0.0f32), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    g.width = w.max(ew) + 24.0;
    g.height = h.max(eh) + 24.0;
}

/// Moves box `id` to (x, y) (not above or left of the origin) and routes its edges again; the edges become straight, their `rev` mark is cleared and
/// `long` is decided again by the route length.
pub fn move_node(g: &mut Graph, id: usize, x: f32, y: f32) {
    if id >= g.nodes.len() { return; }
    g.nodes[id].x = x.max(0.0);
    g.nodes[id].y = y.max(0.0);
    reroute(g, &[id]);
}

fn reroute(g: &mut Graph, moved: &[usize]) {
    for ei in 0..g.edges.len() {
        if !(moved.contains(&g.edges[ei].from) || moved.contains(&g.edges[ei].to)) { continue; }
        let pts = route(g, ei);
        let e = &mut g.edges[ei];
        e.long = e.span >= crate::schem::LONG_SPAN || crate::schem::path_len(&pts) > crate::schem::LONG_LEN;
        e.pts = pts;
        e.rev = false;
    }
    g.stats.long_edges = g.edges.iter().filter(|e| e.long).count();
    update_bounds(g);
}

/// Moves the boxes that have a saved position; returns how many were found (boxes that no longer exist are ignored).
pub fn apply_positions(g: &mut Graph, p: &Positions) -> usize {
    let keys: HashMap<String, usize> = g.nodes.iter().map(|n| (node_key(n), n.id)).collect();
    let mut moved: Vec<usize> = vec![];
    for (k, &(x, y)) in &p.pos {
        if let Some(&id) = keys.get(k) { g.nodes[id].x = x.max(0.0); g.nodes[id].y = y.max(0.0); moved.push(id); }
    }
    if !moved.is_empty() { reroute(g, &moved); }
    moved.len()
}

// ------------------------------------------------------------------------------------------------------------------ size cap

/// The most the viewer reads from a Yosys JSON file (a design of many thousand cells is tens of MiB).
pub const MAX_JSON_MIB: u64 = 256;

/// Reads a Yosys JSON file unless it is larger than the cap (`mib`).
pub fn read_json_capped(path: &Path, mib: u64) -> Result<String, String> {
    let len = crate::fsx::metadata(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?.len();
    if len > mib * 1024 * 1024 {
        return Err(format!("the Yosys JSON {} is {:.0} MiB, more than the {mib} MiB the schematic reads: draw a smaller design (fewer files) or open one module at a time", path.display(), len as f64 / 1048576.0));
    }
    crate::fsx::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schem::{self, Opts};

    const MINI: &str = include_str!("../tests/fixtures/schem/mini-cpu.json");

    fn docs() -> Vec<String> { ["mini_alu.sv", "mini_board_top.sv", "mini_ce_gen.sv", "mini_cpu.sv", "mini_ctrl.sv", "mini_debounce.sv", "mini_ram.sv", "mini_rom.sv", "mini_sync.sv"].iter().map(|s| s.to_string()).collect() }

    fn lines(t: &str) -> Vec<String> { t.lines().map(|l| l.to_string()).collect() }

    #[test]
    fn constructs_are_named_by_the_first_code_line_of_the_range() {
        let src = lines("module m;\n  // the state register\n  always_ff @(posedge clk) begin\n    if (!rst_n) s <= 0;\n  end\n  always_comb begin\n    case (opcode)\n      0: y = 1;\n    endcase\n  end\n  assign q = a & b; // and\n  assign #5 z = ~a;\n  generate\n  for (genvar i = 0; i < 4; i++) begin : g\n  end\n  endgenerate\n  acc <= acc + 1;\n  x = 3;\n  unique case (st)\n  initial begin\n  function automatic [3:0] f(input a);\n  /* only a comment */\n");
        assert_eq!(construct_name(&src, 3, 5).as_deref(), Some("always_ff @(posedge clk)"), "head cut at begin");
        assert_eq!(construct_name(&src, 2, 5).as_deref(), Some("always_ff @(posedge clk)"), "a comment line first is skipped");
        assert_eq!(construct_name(&src, 6, 10).as_deref(), Some("always_comb"));
        assert_eq!(construct_name(&src, 7, 9).as_deref(), Some("case (opcode)"));
        assert_eq!(construct_name(&src, 11, 11).as_deref(), Some("assign q"));
        assert_eq!(construct_name(&src, 12, 12).as_deref(), Some("assign z"), "a delay after assign is skipped");
        assert_eq!(construct_name(&src, 13, 16).as_deref(), Some("generate"));
        assert_eq!(construct_name(&src, 14, 15).as_deref(), Some("for genvar i = 0; i < 4; i++"), "a for loop names its header");
        assert_eq!(construct_name(&src, 17, 17).as_deref(), Some("acc <="));
        assert_eq!(construct_name(&src, 18, 18).as_deref(), Some("x ="));
        assert_eq!(construct_name(&src, 19, 19).as_deref(), Some("unique case (st)"));
        assert_eq!(construct_name(&src, 20, 20).as_deref(), Some("initial"));
        assert_eq!(construct_name(&src, 21, 21).as_deref(), Some("function f"));
        assert_eq!(construct_name(&src, 22, 22), None, "a range of comments only has no construct");
        assert_eq!(construct_name(&src, 99, 100), None, "a range outside the file");
        let long = lines("always_ff @(posedge some_very_long_clock_name_here or negedge another_long_reset_name) begin");
        assert!(construct_name(&long, 1, 1).unwrap().chars().count() <= 34);
    }

    #[test]
    fn a_source_cache_reads_a_file_once_and_remembers_a_missing_one() {
        let d = crate::fsx::temp_dir().join(format!("similera-srccache-{}", std::process::id()));
        crate::fsx::create_dir_all(&d).unwrap();
        crate::fsx::write(d.join("a.sv"), "assign y = a;\n").unwrap();
        let c = SrcCache::new(&d);
        assert_eq!(c.lines("a.sv").unwrap().len(), 1);
        crate::fsx::remove_file(d.join("a.sv")).unwrap();
        assert!(c.lines("a.sv").is_some(), "the second read comes from the cache");
        assert!(c.lines("missing.sv").is_none());
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn cluster_boxes_get_construct_names_when_the_source_is_available_and_keep_their_range() {
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        let mut o = Opts::default();
        o.detail = Detail::Clusters;
        o.split_instances = false;
        let plain = schem::build(&nl, "mini_board_top", &o).unwrap();
        assert!(plain.nodes.iter().all(|n| n.construct.is_empty()), "no sources, no construct names");
        // a source file that has code on every line: every cluster of it gets a name
        let text: String = (1..=400).map(|i| format!("assign w{i} = a;\n")).collect();
        let cache = SrcCache::from_texts(&docs().iter().map(|d| (d.as_str(), text.as_str())).collect::<Vec<_>>());
        o.sources = Some(Arc::new(cache));
        let named = schem::build(&nl, "mini_board_top", &o).unwrap();
        let clusters: Vec<&Node> = named.nodes.iter().filter(|n| n.end > 0).collect();
        assert!(!clusters.is_empty());
        for n in clusters.iter().filter(|n| !n.construct.is_empty()) {
            assert_eq!(n.label, n.construct, "the label is the construct");
            assert!(n.sub[0].contains(':') && n.sub[0].contains(&n.line.to_string()), "the range is the first sub line: {:?}", n.sub);
            assert!(n.construct.starts_with("assign w"));
        }
        assert!(clusters.iter().any(|n| !n.construct.is_empty()));
        assert_eq!(plain.nodes.len(), named.nodes.len(), "naming never changes the boxes");
    }

    #[test]
    fn names_match_by_their_tail_and_ignore_bit_ranges() {
        assert!(names_match("acc", "acc"));
        assert!(names_match("acc[7:0]", "dut.u_cpu.acc"));
        assert!(names_match("u_cpu.acc", "vwf_tb.dut.u_cpu.acc"));
        assert!(names_match("vwf_tb/dut/acc", "acc[3]"));
        assert!(!names_match("acc", "dut.u_cpu.acc2"));
        assert!(!names_match("pc", "acc"));
        assert!(!names_match("u_alu.acc", "u_cpu.acc"), "different parents");
        assert!(!names_match("", "acc"));
        assert_eq!(net_base("acc[3:0]"), "acc");
        assert_eq!(net_base("x+"), "x");
        assert_eq!(net_base("plain"), "plain");
    }

    #[test]
    fn probe_names_and_find_net_work_on_the_real_mini_cpu_graph() {
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        let mut o = Opts::default();
        o.detail = Detail::Modules;
        let g = schem::build(&nl, "mini_board_top", &o).unwrap();
        // every box that has an edge has some probe name; the names are plain (no bit ranges, no anonymous nets)
        let mut seen = 0;
        for n in &g.nodes {
            let names = probe_names(&g, n.id);
            if g.edges.iter().any(|e| e.from == n.id || e.to == n.id) { assert!(!names.is_empty(), "{}", n.label); seen += 1; }
            for s in &names { assert!(!s.contains('[') && !s.is_empty(), "{s}"); }
        }
        assert!(seen > 3);
        // a net that an edge carries is found from its name, with both ends as the hit
        let e = g.edges.iter().position(|e| !net_base(&e.name).is_empty() && !is_anon(net_base(&e.name))).expect("a named edge");
        let nm = net_base(&g.edges[e].name).to_string();
        let hit = find_net(&g, &format!("tb.dut.{nm}")).expect("found by the tail of a hierarchical name");
        assert!(hit.nodes.contains(&g.edges[hit.edge.unwrap()].from) && hit.nodes.len() == 2);
        assert!(find_net(&g, "no_such_net_anywhere").is_none());
        // a port is found by its name
        let port = g.nodes.iter().find(|n| matches!(n.kind, NodeKind::PortIn)).unwrap();
        let hit = find_net(&g, net_base(&port.label)).expect("a port by its name");
        assert!(hit.nodes.contains(&port.id));
    }

    #[test]
    fn the_box_order_reads_left_to_right_then_top_to_bottom() {
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        let g = schem::build(&nl, "mini_board_top", &Opts { detail: Detail::Modules, ..Opts::default() }).unwrap();
        let o = layout_order(&g);
        assert_eq!(o.len(), g.nodes.len());
        let mut s = o.clone();
        s.sort_unstable();
        s.dedup();
        assert_eq!(s.len(), g.nodes.len(), "every box exactly once");
        for w in o.windows(2) { assert!(g.nodes[w[0]].x <= g.nodes[w[1]].x + 5.0, "x never goes back by more than the rounding"); }
    }

    fn mini_graph() -> Graph {
        let nl = schem::parse_netlist(MINI, &docs()).unwrap();
        schem::build(&nl, "mini_board_top", &Opts { detail: Detail::Modules, ..Opts::default() }).unwrap()
    }

    #[test]
    fn positions_round_trip_and_a_moved_box_reroutes_its_edges() {
        let d = crate::fsx::temp_dir().join(format!("similera-pos-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        crate::fsx::create_dir_all(&d).unwrap();
        let mut g = mini_graph();
        let id = g.nodes.iter().position(|n| !matches!(n.kind, NodeKind::PortIn | NodeKind::PortOut)).unwrap();
        let before = g.nodes[id].x;
        move_node(&mut g, id, before + 300.0, 40.0);
        assert_eq!((g.nodes[id].x, g.nodes[id].y), (before + 300.0, 40.0));
        for e in g.edges.iter().filter(|e| e.from == id || e.to == id) {
            let (a, b) = (&g.nodes[e.from], &g.nodes[e.to]);
            assert_eq!(e.pts.first().copied(), Some((a.x + a.w, a.y + a.h / 2.0)), "the route starts at the source box");
            assert_eq!(e.pts.last().copied(), Some((b.x, b.y + b.h / 2.0)), "and ends at the sink box");
            assert!(!e.rev);
        }
        assert!(g.width >= before + 300.0 + g.nodes[id].w);
        // save, load, apply to a fresh graph
        let p = Positions { module: "mini_board_top".into(), level: "modules".into(), pos: [(node_key(&g.nodes[id]), (g.nodes[id].x, g.nodes[id].y))].into_iter().collect() };
        save_positions(&d, &p).unwrap();
        assert!(pos_path(&d, "mini_board_top", "modules").fs_exists());
        let back = load_positions(&d, "mini_board_top", "modules").unwrap();
        assert_eq!(back.pos.len(), 1);
        let mut g2 = mini_graph();
        assert_eq!(apply_positions(&mut g2, &back), 1);
        assert_eq!((g2.nodes[id].x, g2.nodes[id].y), (before + 300.0, 40.0));
        // an empty set removes the file
        save_positions(&d, &Positions { module: "mini_board_top".into(), level: "modules".into(), pos: BTreeMap::new() }).unwrap();
        assert!(!pos_path(&d, "mini_board_top", "modules").fs_exists());
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn a_bad_positions_file_is_an_error_a_missing_one_is_empty_and_unknown_keys_are_ignored() {
        let d = crate::fsx::temp_dir().join(format!("similera-pos2-{}", std::process::id()));
        let _ = crate::fsx::remove_dir_all(&d);
        assert!(load_positions(&d, "m", "lines").unwrap().pos.is_empty(), "no file: empty");
        let path = pos_path(&d, "m", "lines");
        crate::fsx::create_dir_all(path.parent().unwrap()).unwrap();
        crate::fsx::write(&path, "{ not json").unwrap();
        assert!(load_positions(&d, "m", "lines").unwrap_err().contains("not valid JSON"));
        crate::fsx::write(&path, r#"{"version":9,"module":"m","level":"lines","positions":{}}"#).unwrap();
        assert!(load_positions(&d, "m", "lines").unwrap_err().contains("newer"));
        crate::fsx::write(&path, r#"{"version":1,"module":"other","level":"lines","positions":{}}"#).unwrap();
        assert!(load_positions(&d, "m", "lines").unwrap_err().contains("another module"));
        crate::fsx::write(&path, r#"{"version":1,"module":"m","level":"lines","future_key":[1,2],"positions":{"in|a":[10,20],"bad":"x","box|f|1|0|":[1.5,2.5]}}"#).unwrap();
        let p = load_positions(&d, "m", "lines").unwrap();
        assert_eq!(p.pos.len(), 2, "unknown keys and malformed entries are ignored: {:?}", p.pos);
        assert_eq!(p.pos["in|a"], (10.0, 20.0));
        let _ = crate::fsx::remove_dir_all(&d);
    }

    #[test]
    fn a_json_over_the_cap_is_refused_with_a_message() {
        let f = crate::fsx::temp_dir().join(format!("similera-big-{}.json", std::process::id()));
        crate::fsx::write(&f, vec![b' '; 3 * 1024 * 1024]).unwrap();
        let e = read_json_capped(&f, 2).unwrap_err();
        assert!(e.contains("more than the 2 MiB"), "{e}");
        assert!(read_json_capped(&f, 4).is_ok());
        let _ = crate::fsx::remove_file(&f);
        assert!(read_json_capped(&f, 4).unwrap_err().contains("cannot read"));
    }
}

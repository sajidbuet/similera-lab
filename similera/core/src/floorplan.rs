// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-05 (report 64, row S3): the device floorplan, the data side. No GUI types.
// - The device: the X-Ray tile grid of the part (`<xray_db>/<device>/tilegrid.json`, in the bundle's data folder): every tile with its grid
//   position, its type and its sites. Block RAM and DSP tiles stand at the bottom row of a 5-row block (the 4 tiles above are NULL) [M].
// - The design: the routed netlist nextpnr-himbaechel writes with `--write` (`build/<top>_placed.json`, the `{placed}` placeholder of the
//   device pack): every cell has its bel in `NEXTPNR_BEL` ("SLICE_X2Y75/D5LUT", "IOB_X0Y57/IOB33S.PAD", "BUFGCTRL_X0Y16/BUFGCTRL") [M].
//   `--placed-svg` of this nextpnr build writes an empty picture [M], so the drawing is ours.
// - A cell's group (its colour) is the design file of its `src` attribute (248 of 445 MINI-CPU cells have one [M]), else the first level of
//   its hierarchical name, else "(no source)" (cells that synthesis made, named `$auto...` / `$abc...`).
// - Chips without X-Ray data (Gowin): the tile map in `core/tiles/<chip>.json`, made from Apicula's chip data by `tools/gowin-tiles.py`. nextpnr names
//   their bels `X<column>Y<row>/<bel>`, so the tile is the site; the routed netlist of the run (`{routed}`) is the placed design, no rerun is needed.
use crate::fsx::PathExt as _;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What a tile is, for drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Clb, Bram, Dsp, Io, Clock, Interconnect, Other, Empty }

impl Kind {
    pub fn of(ty: &str) -> Kind {
        if ty.starts_with("CLBL") { Kind::Clb }
        else if ty == "BRAM_L" || ty == "BRAM_R" { Kind::Bram }
        else if ty == "DSP_L" || ty == "DSP_R" { Kind::Dsp }
        else if ty.contains("IOB33") || ty.contains("IOI3") { Kind::Io }
        else if ty.starts_with("CLK_") || ty.starts_with("CMT_") || ty.starts_with("HCLK_CMT") { Kind::Clock }
        else if ty.starts_with("INT_") { Kind::Interconnect }
        else if ty == "NULL" || ty.starts_with("VBRK") || ty.contains("BRK") || ty.contains("TERM") || ty.contains("FEEDTHRU") || ty.starts_with("VFRAME") { Kind::Empty }
        else { Kind::Other }
    }
    /// Rows a tile covers upwards from its own row (block RAM and DSP: 5).
    pub fn rows(self) -> u16 { match self { Kind::Bram | Kind::Dsp => 5, _ => 1 } }
    pub fn label(self) -> &'static str {
        match self { Kind::Clb => "logic (CLB)", Kind::Bram => "block RAM", Kind::Dsp => "DSP", Kind::Io => "I/O", Kind::Clock => "clock", Kind::Interconnect => "interconnect", Kind::Other => "other", Kind::Empty => "" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile { pub name: String, pub x: u16, pub y: u16, /* covered to the right, and upwards */ pub cols: u16, pub rows: u16, pub kind: Kind, pub ty: String, pub region: String, pub sites: Vec<String> }

/// The tile grid of a device.
#[derive(Clone, Debug, Default)]
pub struct Grid { pub device: String, pub w: u16, pub h: u16, pub tiles: Vec<Tile>, pub family: Family, site_tile: HashMap<String, usize> }

/// Where the tile grid comes from: it decides the words (CLB or CFU, clock regions or none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family { #[default] Xray, Map }

#[derive(Deserialize)]
struct RawTile { grid_x: u16, grid_y: u16, #[serde(rename = "type")] ty: String, #[serde(default)] clock_region: Option<String>, #[serde(default)] sites: HashMap<String, String> }

impl Grid {
    /// Parses `tilegrid.json` (empty tiles are left out; the grid size still covers them).
    pub fn parse(device: &str, text: &str) -> Result<Grid, String> {
        let raw: HashMap<String, RawTile> = serde_json::from_str(text).map_err(|e| format!("the tile grid of {device} cannot be read: {e}"))?;
        let mut g = Grid { device: device.into(), ..Default::default() };
        let mut v: Vec<(String, RawTile)> = raw.into_iter().collect();
        v.sort_by(|a, b| (a.1.grid_y, a.1.grid_x).cmp(&(b.1.grid_y, b.1.grid_x)));
        for (name, t) in v {
            g.w = g.w.max(t.grid_x + 1); g.h = g.h.max(t.grid_y + 1);
            let kind = Kind::of(&t.ty);
            if kind == Kind::Empty { continue; }
            let mut sites: Vec<String> = t.sites.into_keys().collect();
            sites.sort();
            for s in &sites { g.site_tile.insert(s.clone(), g.tiles.len()); }
            g.tiles.push(Tile { name, x: t.grid_x, y: t.grid_y, cols: 1, rows: kind.rows(), kind, ty: t.ty, region: t.clock_region.unwrap_or_default(), sites });
        }
        if g.tiles.is_empty() { return Err(format!("the tile grid of {device} has no tiles")); }
        Ok(g)
    }

    pub fn load(xray_db: &Path, device: &str) -> Result<Grid, String> {
        let f = tilegrid_path(xray_db, device);
        let t = crate::fsx::read_to_string(&f).map_err(|e| format!("cannot read {}: {e} (Settings > Device data installs the part's data)", f.display()))?;
        Grid::parse(device, &t)
    }

    /// The grid of a tile map (`core/tiles`): column x and row y of the map are the tile `X<x>Y<y>`, which is also its only site. A block RAM or DSP
    /// stands in its first tile and covers the auxiliary tiles right of it (3 and 9 columns).
    pub fn from_map(m: &TileMap) -> Grid {
        let mut g = Grid { device: m.chip.clone(), w: m.cols, h: m.rows, family: Family::Map, ..Default::default() };
        for (y, row) in m.map.iter().enumerate() {
            let row = row.as_bytes();
            for (x, &c) in row.iter().enumerate() {
                let (kind, ty, aux, max) = match c {
                    b'L' => (Kind::Clb, "logic", 0, 1), b'M' => (Kind::Clb, "logic with RAM", 0, 1), b'I' => (Kind::Io, "I/O", 0, 1),
                    b'B' => (Kind::Bram, "BSRAM", b'b', 3), b'D' => (Kind::Dsp, "DSP", b'd', 9),
                    b'P' => (Kind::Clock, "PLL", 0, 1), b'C' => (Kind::Clock, "clock", 0, 1),
                    _ => continue,
                };
                let cols = 1 + row[x + 1..].iter().take(max - 1).take_while(|&&a| aux != 0 && a == aux).count();
                let name = format!("X{x}Y{y}");
                g.site_tile.insert(name.clone(), g.tiles.len());
                g.tiles.push(Tile { name: name.clone(), x: x as u16, y: y as u16, cols: cols as u16, rows: 1, kind, ty: ty.into(), region: String::new(), sites: vec![name] });
            }
        }
        g
    }

    /// What a kind of tile is called on this device.
    pub fn label(&self, k: Kind) -> &'static str { if self.family == Family::Map && k == Kind::Clb { "logic (CFU)" } else { k.label() } }

    /// The tile that holds a site.
    pub fn tile_of_site(&self, site: &str) -> Option<&Tile> { self.site_tile.get(site).map(|&i| &self.tiles[i]) }
    pub fn tile_index_of_site(&self, site: &str) -> Option<usize> { self.site_tile.get(site).copied() }

    /// Sites of a kind (the denominator of "used / available").
    pub fn count(&self, k: Kind) -> usize { self.tiles.iter().filter(|t| t.kind == k).count() }
}

/// `<xray_db>/<device>/tilegrid.json` (`xray_db` is the family folder, as the device pack's `xray_db`).
pub fn tilegrid_path(xray_db: &Path, device: &str) -> PathBuf { xray_db.join(device).join("tilegrid.json") }

/// The device name of a part: `xc7a100tcsg324-1` -> `xc7a100t` (as flow.rs names the chip database).
pub fn device_of(part: &str) -> String {
    let end = part.char_indices().skip(4).find(|(_, c)| *c == 't').map_or(part.len().min(8), |(i, _)| i + 1);
    part[..end].to_string()
}

/// `core/tiles/<chip>.json` (written by `tools/gowin-tiles.py`): one character per tile (L logic, M logic with RAM, B block RAM, D DSP, b and d their
/// auxiliary tiles, P PLL, C clock and corner, I I/O), and for each package its I/O pins: pin number -> bank, tile, bel.
#[derive(Clone, Debug, Deserialize)]
pub struct TileMap { pub chip: String, pub cols: u16, pub rows: u16, pub map: Vec<String>, pub packages: std::collections::BTreeMap<String, std::collections::BTreeMap<String, (String, String, String)>> }

/// The tile maps in the program, by the id of the chip database in the device pack.
const TILE_MAPS: &[(&str, &str)] = &[("chipdb-GW1N-9C", include_str!("../tiles/GW1N-9C.json")), ("chipdb-GW2A-18C", include_str!("../tiles/GW2A-18C.json")),
    ("chipdb-GW1NS-4", include_str!("../tiles/GW1NS-4.json")), ("chipdb-GW1NZ-1", include_str!("../tiles/GW1NZ-1.json"))];

fn map_text(part: &str) -> Option<(&'static str, String)> {
    let (db, package) = crate::pack::chip_of(part)?;
    Some((TILE_MAPS.iter().find(|m| m.0 == db)?.1, package))
}

/// The tile map of a part and the name of its package, `None` for a part with X-Ray data or a chip without a map.
pub fn tile_map(part: &str) -> Option<(TileMap, String)> {
    let (text, package) = map_text(part)?;
    Some((serde_json::from_str(text).ok()?, package))
}

/// Why there is no Device View for a part, `None` when there is one.
pub fn no_device_view(part: &str) -> Option<&'static str> {
    if crate::pack::pin_file(part, None) == crate::pack::XDC || map_text(part).is_some() { None } else { Some("There is no Device View for this chip yet.") }
}

// ------------------------------------------------------------------------------------------------------------------ the placed design

/// A placed cell: name, type (`SLICE_LUTX`, `SLICE_FFX`, `CARRY4`, `PAD`, ...), site, bel in the site, group (the colour).
#[derive(Clone, Debug, PartialEq)]
pub struct Cell { pub name: String, pub ty: String, pub site: String, pub bel: String, pub group: String, pub src: String }

#[derive(Clone, Debug, Default)]
pub struct Placed { pub top: String, pub cells: Vec<Cell> }

pub const NO_SOURCE: &str = "(no source)";

/// `<top>_placed.json` in the build folder (the `{placed}` placeholder).
pub fn placed_path(build: &Path, top: &str) -> PathBuf { build.join(format!("{top}_placed.json")) }

/// The group of a cell. `src` lists the places that made it, separated by `|` (`mini_debounce.sv:13.5|<bundle>/share/yosys/xilinx/ff_map.v:68.41`
/// [M]): the first one that is not a file of the Yosys library (`share/yosys`) gives the design file. Without one: `instance <first level>` of a
/// hierarchical name that synthesis did not make (`u_cpu.u_ram.mem.0.0/DPR3_0` -> `instance u_cpu`), else NO_SOURCE.
pub fn group_of(name: &str, src: &str) -> String {
    for part in src.split('|') {
        let part = part.trim();
        let Some((file, _)) = part.rsplit_once(':') else { continue };
        let norm = file.replace('\\', "/");
        if norm.contains("share/yosys/") { continue; }
        let base = norm.rsplit('/').next().unwrap_or(&norm);
        if !base.is_empty() { return base.to_string(); }
    }
    if let Some((head, _)) = name.split_once('.') { if !head.is_empty() && !head.contains('$') { return format!("instance {head}"); } }
    NO_SOURCE.to_string()
}

impl Placed {
    /// Parses the `--write` JSON of nextpnr: the cells of the top module that have a `NEXTPNR_BEL` (the PSEUDO_GND / PSEUDO_VCC drivers at
    /// `X0Y0` , the global reset and the voltage reference are left out: they are no site of the grid).
    pub fn parse(text: &str) -> Result<Placed, String> {
        let j: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("the placed design cannot be read: {e}"))?;
        let mods = j.get("modules").and_then(|m| m.as_object()).ok_or("the placed design has no modules")?;
        let (top, m) = mods.iter().find(|(_, v)| v.get("attributes").and_then(|a| a.get("top")).is_some()).or_else(|| mods.iter().next()).ok_or("the placed design has no modules")?;
        let mut p = Placed { top: top.clone(), cells: vec![] };
        if let Some(cells) = m.get("cells").and_then(|c| c.as_object()) {
            for (name, c) in cells {
                let a = c.get("attributes");
                let Some(bel) = a.and_then(|a| a.get("NEXTPNR_BEL")).and_then(|b| b.as_str()) else { continue };
                let Some((site, b)) = bel.split_once('/') else { continue };
                if site.starts_with("X0Y0") || b.starts_with("PSEUDO_") || matches!(b, "GSR" | "BANDGAP") { continue; }
                let ty = c.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string();
                let src = a.and_then(|a| a.get("src")).and_then(|s| s.as_str()).unwrap_or("").to_string();
                p.cells.push(Cell { group: group_of(name, &src), name: name.clone(), ty, site: site.to_string(), bel: b.to_string(), src });
            }
        }
        p.cells.sort_by(|a, b| (&a.site, &a.bel).cmp(&(&b.site, &b.bel)));
        Ok(p)
    }

    pub fn load(build: &Path, top: &str) -> Result<Placed, String> { Placed::read(&placed_path(build, top)) }

    /// Reads a placed or routed netlist of nextpnr.
    pub fn read(f: &Path) -> Result<Placed, String> {
        let t = crate::fsx::read_to_string(&f).map_err(|_| format!("no placed design ({}): run Implementation first", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))?;
        Placed::parse(&t)
    }

    /// Groups by number of cells, largest first.
    pub fn groups(&self) -> Vec<(String, usize)> {
        let mut m: HashMap<&str, usize> = HashMap::new();
        for c in &self.cells { *m.entry(c.group.as_str()).or_default() += 1; }
        let mut v: Vec<(String, usize)> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
}

/// The newest recorded nextpnr command of a project (runs newest first): (arguments, working folder).
pub fn recorded_nextpnr(project: &Path) -> Option<(Vec<String>, PathBuf)> {
    let mut runs: Vec<PathBuf> = crate::fsx::read_dir(project.join("runs")).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.fs_is_dir()).collect();
    runs.sort();
    for r in runs.iter().rev() {
        let Ok(text) = crate::fsx::read_to_string(r.join("commands.jsonl")) else { continue };
        if let Some(v) = text.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).filter(|v| v.get("tool").and_then(|t| t.as_str()) == Some("nextpnr")).last() {
            let args = v.get("args").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            let cwd = v.get("cwd").and_then(|c| c.as_str()).map(PathBuf::from).unwrap_or_else(|| project.to_path_buf());
            return Some((args, cwd));
        }
    }
    None
}

/// The arguments of a rerun that only writes the placed design: the recorded command with `--write <placed>` (replacing one it had), its other
/// outputs sent to side files in the build folder (`-l pnr-placed.log`, `fasm=placed-rerun.fasm`, no `--report`), so the bitstream input, the
/// report and the log of the real run are not touched.
pub fn rerun_args(recorded: &[String], build: &Path, placed: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut i = 0;
    while i < recorded.len() {
        let a = &recorded[i];
        match a.as_str() {
            "--report" | "--write" | "--placed-svg" | "--routed-svg" | "--sdf" => { i += 2; continue; }
            "-l" | "--log" => { out.push(a.clone()); out.push(build.join("pnr-placed.log").display().to_string()); i += 2; continue; }
            "--vopt" if recorded.get(i + 1).map_or(false, |v| v.starts_with("fasm=")) => { out.push(a.clone()); out.push(format!("fasm={}", build.join("placed-rerun.fasm").display())); i += 2; continue; }
            _ => out.push(a.clone()),
        }
        i += 1;
    }
    out.push("--write".into()); out.push(placed.display().to_string());
    out
}

/// True when the placed design is missing or older than the FASM of the last implementation (the FASM is written by every run).
pub fn placed_is_stale(build: &Path, top: &str) -> bool {
    let m = |p: PathBuf| crate::fsx::metadata(p).and_then(|m| m.modified()).ok();
    match (m(placed_path(build, top)), m(build.join(format!("{top}.fasm")))) { (None, _) => true, (Some(p), Some(f)) => p < f, (Some(_), None) => false }
}

/// The placed design of the last implementation. When the flow did not write it (a device pack without `{placed}`, such as the one of the
/// rc.3 bundle) or it is older than the FASM, the newest recorded nextpnr command runs again with `--write` (same seed, same placement; about
/// 5 s for MINI-CPU [M]). The rerun's FASM must equal the run's byte for byte, else nothing is shown (the view would not be the placement of the
/// bitstream). Returns the path and whether nextpnr was run. Blocks until nextpnr exits.
pub fn ensure_placed(project: &Path, top: &str, nextpnr: &Path) -> Result<(PathBuf, bool), String> {
    let build = project.join("build");
    let placed = placed_path(&build, top);
    if !placed_is_stale(&build, top) { return Ok((placed, false)); }
    let _ = crate::fsx::remove_file(&placed);
    let (rec, cwd) = recorded_nextpnr(project).ok_or("no recorded Implementation run: run Implementation first")?;
    let args = rerun_args(&rec, &build, &placed);
    let mut cmd = std::process::Command::new(nextpnr);
    cmd.args(&args).current_dir(&cwd).env_clear().stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    for k in ["SystemRoot", "windir", "TEMP", "TMP"] { if let Ok(v) = std::env::var(k) { cmd.env(k, v); } }
    if let Ok(sr) = std::env::var("SystemRoot") { cmd.env("PATH", format!("{sr}\\System32;{sr}")); }
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); }
    let st = cmd.status().map_err(|e| format!("cannot start {}: {e}", nextpnr.display()))?;
    // the rerun must place exactly as the run did: its FASM (the configuration it would load) must equal the run's, byte for byte
    let (rerun_fasm, run_fasm) = (crate::fsx::read(build.join("placed-rerun.fasm")).ok(), crate::fsx::read(build.join(format!("{top}.fasm"))).ok());
    let _ = crate::fsx::remove_file(build.join("placed-rerun.fasm"));
    if !st.success() || !placed.fs_exists() { let _ = crate::fsx::remove_file(&placed); return Err(format!("nextpnr exited with {} and wrote no placed design (see build/pnr-placed.log)", st.code().map_or("a signal".to_string(), |c| c.to_string()))); }
    if rerun_fasm.is_none() || rerun_fasm != run_fasm {
        let _ = crate::fsx::remove_file(&placed);
        return Err("running nextpnr again did not give the placement of the last implementation (the FASM differs), so no floorplan is shown: run Implementation again".into());
    }
    Ok((placed, true))
}

/// The placed design and the tile grid of a project's last implementation, and whether nextpnr was run for it. `cached`: a grid read before.
pub fn load(project: &Path, top: &str, part: &str, xray_db: &Path, nextpnr: &Path, cached: Option<std::sync::Arc<Grid>>) -> Result<(std::sync::Arc<Grid>, Placed, bool), String> {
    if top.trim().is_empty() { return Err("the project has no top module".into()); }
    if let Some((m, _)) = tile_map(part) {
        let name = crate::pack::file_name(part, "routed", top).ok_or("the device pack names no routed netlist")?;
        let placed = Placed::read(&project.join("build").join(name))?;
        let grid = cached.filter(|g| g.device == m.chip).unwrap_or_else(|| std::sync::Arc::new(Grid::from_map(&m)));
        return Ok((grid, placed, false));
    }
    let device = device_of(part);
    let (_, rerun) = ensure_placed(project, top, nextpnr)?;
    let placed = Placed::load(&project.join("build"), top)?;
    let grid = match cached.filter(|g| g.device == device) { Some(g) => g, None => std::sync::Arc::new(Grid::load(xray_db, &device)?) };
    Ok((grid, placed, rerun))
}

/// The design on the device: for every used tile its cells (indices into `Placed::cells`); cells whose site is not in the grid are counted.
#[derive(Clone, Debug, Default)]
pub struct Floorplan { pub used: HashMap<usize, Vec<usize>>, pub unplaced: Vec<usize> }

impl Floorplan {
    pub fn new(g: &Grid, p: &Placed) -> Floorplan {
        let mut f = Floorplan::default();
        for (i, c) in p.cells.iter().enumerate() {
            match g.tile_index_of_site(&c.site) { Some(t) => f.used.entry(t).or_default().push(i), None => f.unplaced.push(i) }
        }
        f
    }
    /// Used tiles of a kind.
    pub fn used_of(&self, g: &Grid, k: Kind) -> usize { self.used.keys().filter(|&&t| g.tiles[t].kind == k).count() }
    /// The group with the most cells in a tile (its colour).
    pub fn main_group<'a>(&self, p: &'a Placed, tile: usize) -> Option<&'a str> {
        let cells = self.used.get(&tile)?;
        let mut m: HashMap<&str, usize> = HashMap::new();
        for &i in cells { *m.entry(p.cells[i].group.as_str()).or_default() += 1; }
        m.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|x| x.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: &str = r#"{
      "CLBLM_R_X3Y75": {"grid_x": 13, "grid_y": 129, "type": "CLBLM_R", "clock_region": "X0Y1", "sites": {"SLICE_X2Y75": "SLICEM", "SLICE_X3Y75": "SLICEL"}, "bits": {}},
      "BRAM_L_X6Y0": {"grid_x": 19, "grid_y": 207, "type": "BRAM_L", "sites": {"RAMB18_X0Y0": "FIFO18E1", "RAMB36_X0Y0": "RAMBFIFO36E1"}},
      "NULL_X19Y206": {"grid_x": 19, "grid_y": 206, "type": "NULL", "sites": {}},
      "LIOB33_X0Y57": {"grid_x": 0, "grid_y": 150, "type": "LIOB33", "sites": {"IOB_X0Y57": "IOB33S", "IOB_X0Y58": "IOB33M"}},
      "CLK_BUFG_BOT_R_X78Y100": {"grid_x": 78, "grid_y": 108, "type": "CLK_BUFG_BOT_R", "sites": {"BUFGCTRL_X0Y16": "BUFGCTRL"}},
      "INT_L_X2Y75": {"grid_x": 12, "grid_y": 129, "type": "INT_L", "sites": {}}
    }"#;

    const PLACED: &str = r#"{"modules": {"top": {"attributes": {"top": "1"}, "cells": {
      "u_cpu.u_alu.y_reg": {"type": "SLICE_FFX", "attributes": {"NEXTPNR_BEL": "SLICE_X2Y75/AFF", "src": "mini_alu.sv:12.5-12.20|mini_cpu.sv:3.1-3.9"}},
      "u_cpu.pc_lut": {"type": "SLICE_LUTX", "attributes": {"NEXTPNR_BEL": "SLICE_X3Y75/A6LUT"}},
      "$abc$1$x": {"type": "SLICE_LUTX", "attributes": {"NEXTPNR_BEL": "SLICE_X3Y75/B6LUT"}},
      "led[15]": {"type": "PAD", "attributes": {"NEXTPNR_BEL": "IOB_X0Y57/IOB33S.PAD", "src": "C:\\p\\mini_board_top.sv:4.3-4.9"}},
      "$auto$clkbufmap": {"type": "BUFGCTRL", "attributes": {"NEXTPNR_BEL": "BUFGCTRL_X0Y16/BUFGCTRL"}},
      "$PACKER_GND_DRV": {"type": "PSEUDO_GND", "attributes": {"NEXTPNR_BEL": "X0Y0/PSEUDO_GND"}},
      "nowhere": {"type": "SLICE_LUTX", "attributes": {"NEXTPNR_BEL": "SLICE_X99Y99/A6LUT"}},
      "unplaced": {"type": "SLICE_LUTX", "attributes": {}}
    }}}}"#;

    #[test]
    fn the_grid_has_kinds_sites_and_size() {
        let g = Grid::parse("xc7a100t", GRID).unwrap();
        assert_eq!((g.w, g.h), (79, 208));
        assert_eq!(g.tiles.len(), 5, "the NULL tile is left out");
        assert_eq!(g.tile_of_site("SLICE_X2Y75").map(|t| (t.kind, t.x, t.y)), Some((Kind::Clb, 13, 129)));
        assert_eq!(g.tile_of_site("RAMB36_X0Y0").map(|t| t.kind), Some(Kind::Bram));
        assert_eq!(Kind::Bram.rows(), 5);
        assert_eq!(g.tile_of_site("IOB_X0Y58").map(|t| t.kind), Some(Kind::Io));
        assert_eq!(g.tile_of_site("BUFGCTRL_X0Y16").map(|t| t.kind), Some(Kind::Clock));
        assert_eq!(g.count(Kind::Clb), 1);
        assert_eq!(device_of("xc7a100tcsg324-1"), "xc7a100t");
        assert_eq!(device_of("xc7a50tcsg324-1"), "xc7a50t");
    }

    #[test]
    fn the_tile_map_of_the_tang_nano_9k_is_the_chip_and_agrees_with_the_board_pack() {
        let part = "GW1NR-LV9QN88PC6/I5";
        let (m, package) = tile_map(part).unwrap();
        let g = Grid::from_map(&m);
        assert_eq!((g.w, g.h, g.count(Kind::Clb), g.count(Kind::Bram), g.count(Kind::Dsp)), (47, 29, 1080, 26, 5));
        assert_eq!(g.tile_of_site("X0Y14").map(|t| t.kind), Some(Kind::Io));
        let of = |k: Kind| g.tiles.iter().filter(|t| t.kind == k).map(|t| t.cols).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        assert_eq!((of(Kind::Bram), of(Kind::Dsp), of(Kind::Clb)), (vec![3], vec![9], vec![1]));
        assert_eq!((g.label(Kind::Clb), Grid::parse("x", GRID).unwrap().label(Kind::Clb)), ("logic (CFU)", "logic (CLB)"));
        // the banks of the package (Apicula) and of the board pack (the maker's schematic) were written down independently
        let pins = &m.packages[&package];
        let b: serde_json::Value = serde_json::from_str(include_str!("../../boards/tang_nano_9k/board.json")).unwrap();
        for r in b["resources"].as_array().unwrap() {
            let bank = r["bank"].as_str().map(str::to_string).unwrap_or_else(|| r["bank"].to_string());
            assert_eq!(pins[r["pin"].as_str().unwrap()].0, bank, "{r}");
        }
        // phase 8: the chips of the other Tang Nano boards; numbers of logic tiles and block RAMs from the data sheets' LUT4 and BSRAM counts
        for (part, board, clb, bram) in [("GW2AR-LV18QN88C8/I7", include_str!("../../boards/tang_nano_20k/board.json"), 2592, 46), ("GW1NSR-LV4CQN48PC6/I5", include_str!("../../boards/tang_nano_4k/board.json"), 576, 10), ("GW1NZ-LV1QN48C6/I5", include_str!("../../boards/tang_nano_1k/board.json"), 144, 4)] {
            let (m, package) = tile_map(part).expect(part);
            let g = Grid::from_map(&m);
            assert_eq!((g.count(Kind::Clb), g.count(Kind::Bram)), (clb, bram), "{part}");
            let b: serde_json::Value = serde_json::from_str(board).unwrap();
            for r in b["resources"].as_array().unwrap() {
                let bank = r["bank"].as_str().map(str::to_string).unwrap_or_else(|| r["bank"].to_string());
                assert_eq!(m.packages[&package][r["pin"].as_str().unwrap()].0, bank, "{part}: {r}");
            }
        }
        assert!(no_device_view(part).is_none() && no_device_view("xc7a100tcsg324-1").is_none() && tile_map("xc7a100tcsg324-1").is_none());
    }

    #[test]
    fn a_rerun_writes_only_the_placed_design() {
        let rec: Vec<String> = ["--device", "xc7a100tcsg324-1", "--json", "b/t.json", "--vopt", "xdc=t.xdc", "--vopt", "fasm=b/t.fasm", "--freq", "100", "--report", "b/t_report.json", "-l", "b/pnr.log"].iter().map(|s| s.to_string()).collect();
        let b = Path::new("B");
        let a = rerun_args(&rec, b, &b.join("t_placed.json"));
        let s = a.join(" ");
        assert!(s.contains("--vopt xdc=t.xdc") && s.contains("--freq 100") && s.contains("--json b/t.json"), "{s}");
        assert!(!s.contains("--report") && !s.contains("b/pnr.log") && !s.contains("fasm=b/t.fasm"), "the real outputs are not touched: {s}");
        assert!(s.contains(&format!("-l {}", b.join("pnr-placed.log").display())) && s.contains(&format!("fasm={}", b.join("placed-rerun.fasm").display())), "{s}");
        assert!(s.ends_with(&format!("--write {}", b.join("t_placed.json").display())), "{s}");
        // a recorded --write (a new pack) is replaced, not doubled
        let mut r2 = rec.clone(); r2.push("--write".into()); r2.push("b/t_placed.json".into());
        assert_eq!(rerun_args(&r2, b, &b.join("t_placed.json")).iter().filter(|x| *x == "--write").count(), 1);
    }

    #[test]
    fn cells_get_sites_groups_and_tiles() {
        let p = Placed::parse(PLACED).unwrap();
        assert_eq!(p.top, "top");
        assert_eq!(p.cells.len(), 6, "the ground driver and the cell without a bel are left out: {:?}", p.cells);
        let by = |n: &str| p.cells.iter().find(|c| c.name == n).unwrap().clone();
        assert_eq!((by("u_cpu.u_alu.y_reg").site, by("u_cpu.u_alu.y_reg").bel, by("u_cpu.u_alu.y_reg").group), ("SLICE_X2Y75".to_string(), "AFF".to_string(), "mini_alu.sv".to_string()));
        assert_eq!(by("u_cpu.pc_lut").group, "instance u_cpu", "no src: the first level of the name");
        assert_eq!(group_of("$auto$ff.cc:337:slice$2112", "mini_debounce.sv:13.5|C:\\b\\oss\\bin\\../share/yosys/xilinx/ff_map.v:68.41-68.95"), "mini_debounce.sv");
        assert_eq!(group_of("$auto$x", "C:\\b\\oss\\bin\\../share/yosys/xilinx/lut_map.v:47.26-48.41"), NO_SOURCE, "only the library: no design file");
        assert_eq!(group_of("acc[0]$LUT$$auto$alumacc.cc:576", ""), NO_SOURCE, "a name that synthesis made");
        assert_eq!(by("$abc$1$x").group, NO_SOURCE);
        assert_eq!(by("led[15]").group, "mini_board_top.sv", "a full path is cut to the file name");
        let g = Grid::parse("xc7a100t", GRID).unwrap();
        let f = Floorplan::new(&g, &p);
        assert_eq!(f.unplaced.len(), 1, "SLICE_X99Y99 is not in this grid");
        let clb = g.tile_index_of_site("SLICE_X2Y75").unwrap();
        assert_eq!(f.used[&clb].len(), 3);
        assert_eq!(f.used_of(&g, Kind::Clb), 1);
        assert_eq!(f.used_of(&g, Kind::Io), 1);
        assert!(f.main_group(&p, clb).is_some());
        let groups = p.groups();
        assert_eq!(groups.iter().map(|x| x.1).sum::<usize>(), 6);
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Settings that persist between runs: a plain key=value file (no serde needed) in %APPDATA%\similera\ (override: SIMILERA_CONFIG_DIR).
use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx
use std::path::{Path, PathBuf};

pub const TOOLS: [&str; 6] = ["yosys", "iverilog", "vvp", "nextpnr", "fpga-as", "openFPGALoader"];
/// Developer-PC fallback used only if no bundle is configured and none is found next to the executable.

/// U-4b: what the New Project wizard starts from each time it opens (Settings > New project, saved as `np_*` keys of gui.cfg). Empty texts mean the
/// built-in choice (the projects folder, the first board, the led4 example, the counter template, the wizard's own constraints rule).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewDefaults {
    pub location: String,
    /// a board id (it sets the part)
    pub board: String,
    /// "example", "template", "files" or "empty"
    pub starter: String,
    pub example: String,
    pub template: String,
    /// "own" (the example's), "board_clock", "none" or "import"
    pub constraints: String,
    /// project keys written into similera.proj at creation (D8): netlist_vcd_cap_mb, board_vcd_cap_mb, sim_vcd_cap_mb, sim_timeout_s, runs_keep
    pub limits: Vec<(String, u64)>,
}

impl NewDefaults {
    pub const STARTERS: [(&'static str, &'static str); 4] = [("example", "An example"), ("template", "A template"), ("files", "Existing files"), ("empty", "An empty project")];
    pub const CONSTRAINTS: [(&'static str, &'static str); 5] = [("", "The wizard's rule (the example's own file; else the board clock if the top module has a clock port, else none)"), ("own", "The example's own file"), ("board_clock", "The board's clock only"), ("none", "None"), ("import", "Import an .xdc file")];
    pub fn limit(&self, key: &str) -> Option<u64> { self.limits.iter().find(|x| x.0 == key).map(|x| x.1) }
    pub fn set_limit(&mut self, key: &str, v: Option<u64>) {
        self.limits.retain(|x| x.0 != key);
        if let Some(v) = v { self.limits.push((key.to_string(), v)); }
    }
}

#[derive(Clone)]
pub struct Config {
    pub np: NewDefaults,         // U-4b: New project defaults
    pub dark: bool,
    pub ui_scale: f32,
    pub editor_pt: f32,
    pub bundle: String,        // empty = auto-detect
    pub tools: Vec<String>,    // per tool in TOOLS; empty = default inside the bundle
    pub recent: Vec<String>,
    pub last: String,
    pub full_menu: bool,       // classic menu bar under the title bar (default off: the three-bar menu button is used)
    pub bar: u8,               // 0 off, 1 toolbar, 2 ribbon
    pub ribbon_collapsed: bool, // ribbon shows only its tab strip
    pub animate_logo: bool,    // the logo animates on mouse over and click (default on)
    pub wave_cursors: String,   // hidden waveform cursors: "" none (default), "a", "b" or "ab"
    pub wave_grid: String,      // waveform grid settings, one line (see grid.rs); empty = default
    pub theme: String,          // colour theme id (see theme.rs); empty = from `dark`
    pub pin_top: bool,          // keep the window on top of other windows: for this run only, never saved (a saved pin hid the windows opened from the taskbar)
    pub animations: bool,       // short slide of the overlay of a collapsed pane (default on)
    pub lint_auto: bool,        // run the lint check before synthesis (Settings > Flow; default OFF; advisory, never blocks the flow)
    pub first_run_done: bool,   // the environment check page was shown once at start (GS-1); it never blocks and is always in Tools > Check Environment
    pub verbosity: String,      // verbosity level of the flow: normal, verbose or debug (GS-12; Settings > Flow)
    pub sync_scroll: bool,      // GS-15 (5.4.7): two editor panes scroll together (default off; Window > Sync scrolling)
    pub msgs_keep: bool,
    pub lab_instructor: bool,
    pub lab_pc_mode: bool,      // Lab PC mode: ask who is at this shared PC at launch, offer to clear leftovers, remind on exit (author 2026-12-13); off by default   // Lab panel: show the instructor's tools (Edit a copy); off by default, so students do not click them (author 2026-12-13)        // Messages: keep every run's messages (true) or let a new run of a step replace that step's earlier ones (false, the default; author 2026-12-13)
    pub split_view: bool,       // GS-15: the tab menu with Split right / Split down / Move to other pane, Window > Split view and Ctrl+\ (default ON here; the spec says off: see GS15-NOTES.md)
    pub editor_font: String,    // GS-16: "" default, "builtin", "custom", or the family name of an installed font (see fonts.rs)
    pub editor_font_path: String, // GS-16: the font file of an installed or custom font (only the path is stored; no font is ever copied)
    pub log_follow: bool,       // GS-16: log and console text scales with the editor size (default off)
    pub schem_detail: String,   // GS-6v: the level a schematic starts at: auto, modules, clusters or lines (Settings > Flow)
    pub schem_wheel_scroll: bool, // GS-6v: the wheel scrolls the schematic and Ctrl+wheel zooms (default off: the wheel zooms)
    pub schem_all_wires: bool,  // GS-6v: long wires are drawn in full, not as two stubs with the net name (default off)
    pub schem_cluster_cap: usize, // GS-6v: Auto shows the clusters level when it has at most this many boxes, else one box per file (default 60)
    pub live_refresh: u32,      // Board Simulation live mode: ms between two refreshes of the picture, 0 = Auto (default)
    pub live_low_prio: bool,    // Board Simulation live mode: the simulator runs below normal priority (default on)
    pub board_wave_coarse: bool, // Board Simulation, Verilator: "waveform detail: coarse", outputs recorded every 4 clocks (report 74; default off)
    pub board_fast: bool,       // Board Simulation, SIMILERA Web only: live runs use the fast engine when the design is in its checked set (report 82; default off)
    pub board_keys: bool,       // Board Simulation: the arrow keys press BTNU/BTND/BTNL/BTNR, Enter and Space BTNC (default off)
    pub board_engine: String,   // Board Simulation: "icarus" (default) or "verilator"
    pub board_all_parts: bool,  // Board Simulation: the sensor panel also lists the parts the design does not use, greyed out (default off)
    pub board_strip: bool,      // Board Simulation: the Pmod strip under the board drawing is shown (default on; off gives the board the height)
    pub board_arrows_ps2: bool, // Board Simulation: with the USB keyboard (PS/2) in use, the arrow keys, Enter and Space go to it, not the buttons (default off)
    pub live_check: bool,       // N-06: check the design while typing (Settings > Flow; default ON; on a copy, nothing is saved)
    pub sim_timeout_s: u64,     // G-01: time limit of Run Simulation in seconds, 0 = none (Settings > Flow; default 60); the project key sim_timeout_s wins
    pub loader_backend: String, // DEC-103/105: auto (default), ftdi or ofl (Settings > Tools and paths > Loader backend; see core backend.rs)
}

/// Editor size limits in points: the Settings slider, Ctrl+wheel and the loader all use these (the loader used to clamp to 9..28: defect).
pub const EDITOR_PT_MIN: f32 = 8.0;
pub const EDITOR_PT_MAX: f32 = 40.0;

impl Default for Config {
    fn default() -> Self { Config { np: NewDefaults::default(), dark: true, ui_scale: 1.0, editor_pt: 14.0, bundle: String::new(), tools: vec![String::new(); TOOLS.len()], recent: vec![], last: String::new(), full_menu: false, bar: 2, ribbon_collapsed: false, animate_logo: true, wave_grid: String::new(), wave_cursors: String::new(), theme: "dark".into(), pin_top: false, animations: true, lint_auto: false, first_run_done: false, verbosity: "normal".into(), editor_font: String::new(), editor_font_path: String::new(), log_follow: false, msgs_keep: false, lab_instructor: false, lab_pc_mode: false, split_view: true, sync_scroll: false, schem_detail: "auto".into(), schem_wheel_scroll: false, schem_all_wires: false, schem_cluster_cap: 60, live_refresh: 0, live_low_prio: true, board_fast: false, board_keys: false, board_engine: "icarus".into(), board_all_parts: false, board_strip: true, board_arrows_ps2: false, board_wave_coarse: false, sim_timeout_s: similera_core::simcheck::DEFAULT_SIM_TIMEOUT_S, live_check: true, loader_backend: "auto".into() } }
}

/// A value written to the one-line-per-key settings file (a line break in a typed path would split the key).
fn one_line(s: &str) -> String { s.replace(['\r', '\n'], " ") }

pub fn dir() -> PathBuf {
    similera_core::datapack::settings_dir()
}

impl Config {
    pub fn load() -> Config {
        let mut c = Config::default();
        similera_core::datapack::migrate_legacy_settings(&dir());
        let Ok(text) = similera_core::fsx::read_to_string(dir().join("gui.cfg")) else { return c };
        let mut has_theme = false;
        for l in text.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "dark" => c.dark = v != "0",
                "theme" => if !v.is_empty() { c.theme = v.into(); has_theme = true; },
                "animations" => c.animations = v != "0",
                "lint_auto" => c.lint_auto = v == "1",
                "live_check" => c.live_check = v != "0",
                "first_run_done" => c.first_run_done = v == "1",
                "split_view" => c.split_view = v != "0",
            "msgs_keep" => c.msgs_keep = v == "1",
            "lab_instructor" => c.lab_instructor = v == "1",
            "lab_pc_mode" => c.lab_pc_mode = v == "1",
                "sync_scroll" => c.sync_scroll = v == "1",
                "verbosity" => if similera_core::verbosity::Level::parse(v).is_some() { c.verbosity = v.to_ascii_lowercase() },
                "ui_scale" => if let Ok(x) = v.parse::<f32>() { c.ui_scale = x.clamp(0.7, 2.0) },
                "editor_pt" => if let Ok(x) = v.parse::<f32>() { if x.is_finite() { c.editor_pt = x.clamp(EDITOR_PT_MIN, EDITOR_PT_MAX) } },
                "editor_font" => c.editor_font = v.into(),
                "editor_font_path" => c.editor_font_path = v.into(),
                "log_follow" => c.log_follow = v == "1",
                "schem_detail" => if ["auto", "modules", "clusters", "lines"].contains(&v) { c.schem_detail = v.into() },
                "schem_wheel_scroll" => c.schem_wheel_scroll = v == "1",
                "schem_all_wires" => c.schem_all_wires = v == "1",
                "schem_cluster_cap" => if let Ok(x) = v.parse::<usize>() { c.schem_cluster_cap = x.clamp(10, 300) },
                "live_refresh" => if let Ok(x) = v.parse::<u32>() { if [0, 100, 200, 500, 1000].contains(&x) { c.live_refresh = x } },
                "live_low_prio" => c.live_low_prio = v != "0",
                "board_keys" => c.board_keys = v == "1",
                "board_all_parts" => c.board_all_parts = v == "1",
                "board_strip" => c.board_strip = v != "0",
                "board_arrows_ps2" => c.board_arrows_ps2 = v == "1",
                "board_fast" => c.board_fast = v == "1",
                "board_wave_coarse" => c.board_wave_coarse = v == "1",
                "sim_timeout_s" => if let Ok(x) = v.parse::<u64>() { c.sim_timeout_s = x.min(86_400) },
                "board_engine" => c.board_engine = if v == "verilator" { v.into() } else { "icarus".into() },
                // an unknown text (a file from another version) means auto, never an error
                "loader_backend" => c.loader_backend = similera_core::backend::Choice::parse(v).as_str().into(),
                "bundle" => c.bundle = v.into(),
                "last" => c.last = v.into(),
                "full_menu" => c.full_menu = v == "1",
                "ribbon_collapsed" => c.ribbon_collapsed = v == "1",
                "animate_logo" => c.animate_logo = v != "0",
                "wave_grid" => c.wave_grid = v.into(),
                "wave_cursors" => c.wave_cursors = v.chars().filter(|ch| *ch == 'a' || *ch == 'b').collect(),
                "bar" => c.bar = v.parse::<u8>().unwrap_or(2).min(2),
                "recent" => if !v.is_empty() { c.recent.push(v.into()) },
                "np_location" => c.np.location = v.into(),
                "np_board" => c.np.board = v.into(),
                "np_starter" => c.np.starter = if NewDefaults::STARTERS.iter().any(|s| s.0 == v) { v.into() } else { String::new() },
                "np_example" => c.np.example = v.into(),
                "np_template" => c.np.template = v.into(),
                "np_constraints" => c.np.constraints = if NewDefaults::CONSTRAINTS.iter().any(|s| s.0 == v) { v.into() } else { String::new() },
                k if k.starts_with("np_limit.") => if let Ok(x) = v.parse::<u64>() { c.np.set_limit(&k["np_limit.".len()..], Some(x)) },
                k => if let Some(t) = k.strip_prefix("tool.") { if let Some(i) = TOOLS.iter().position(|x| *x == t) { c.tools[i] = v.into(); } },
            }
        }
        if !has_theme { c.theme = if c.dark { "dark".into() } else { "light".into() }; }
        c
    }

    pub fn save(&self) {
        let d = dir();
        let _ = similera_core::fsx::create_dir_all(&d);
        let mut s = format!("dark={}\nui_scale={}\neditor_pt={}\nbundle={}\nlast={}\nfull_menu={}\nbar={}\nribbon_collapsed={}\nanimate_logo={}\nwave_grid={}\nwave_cursors={}\ntheme={}\nanimations={}\nlint_auto={}\nfirst_run_done={}\nverbosity={}\neditor_font={}\neditor_font_path={}\nlog_follow={}\nsplit_view={}\nsync_scroll={}\nschem_detail={}\nschem_wheel_scroll={}\nschem_all_wires={}\nschem_cluster_cap={}\nlive_refresh={}\nlive_low_prio={}\nboard_keys={}\nboard_engine={}\nboard_all_parts={}\nboard_strip={}\nboard_arrows_ps2={}\nboard_wave_coarse={}\nsim_timeout_s={}\nlive_check={}\nloader_backend={}\n", self.dark as u8, self.ui_scale, self.editor_pt, self.bundle, self.last, self.full_menu as u8, self.bar, self.ribbon_collapsed as u8, self.animate_logo as u8, self.wave_grid, self.wave_cursors, self.theme, self.animations as u8, self.lint_auto as u8, self.first_run_done as u8, self.verbosity, one_line(&self.editor_font), one_line(&self.editor_font_path), self.log_follow as u8, self.split_view as u8, self.sync_scroll as u8, self.schem_detail, self.schem_wheel_scroll as u8, self.schem_all_wires as u8, self.schem_cluster_cap, self.live_refresh, self.live_low_prio as u8, self.board_keys as u8, self.board_engine, self.board_all_parts as u8, self.board_strip as u8, self.board_arrows_ps2 as u8, self.board_wave_coarse as u8, self.sim_timeout_s, self.live_check as u8, self.backend().as_str());
        for (i, t) in TOOLS.iter().enumerate() { if !self.tools[i].is_empty() { s.push_str(&format!("tool.{t}={}\n", self.tools[i])); } }
        for r in self.recent.iter().take(8) { s.push_str(&format!("recent={r}\n")); }
        s.push_str(&format!("msgs_keep={}\n", if self.msgs_keep { 1 } else { 0 }));
        s.push_str(&format!("lab_instructor={}\n", if self.lab_instructor { 1 } else { 0 }));
        if self.board_fast { s.push_str("board_fast=1\n"); }
        s.push_str(&format!("lab_pc_mode={}\n", if self.lab_pc_mode { 1 } else { 0 }));
        for (k, v) in [("np_location", &self.np.location), ("np_board", &self.np.board), ("np_starter", &self.np.starter), ("np_example", &self.np.example), ("np_template", &self.np.template), ("np_constraints", &self.np.constraints)] {
            if !v.trim().is_empty() { s.push_str(&format!("{k}={}\n", one_line(v))); }
        }
        for (k, v) in &self.np.limits { s.push_str(&format!("np_limit.{k}={v}\n")); }
        let _ = similera_core::fsx::write(d.join("gui.cfg"), s);
    }

    /// The loader backend choice (an unknown text means `auto`).
    pub fn backend(&self) -> similera_core::backend::Choice { similera_core::backend::Choice::parse(&self.loader_backend) }

    /// The verbosity level of the flow (an unknown saved text means `normal`).
    pub fn level(&self) -> similera_core::verbosity::Level { similera_core::verbosity::Level::parse(&self.verbosity).unwrap_or_default() }

    pub fn add_recent(&mut self, p: &Path) {
        let s = p.display().to_string();
        self.recent.retain(|x| *x != s);
        self.recent.insert(0, s.clone());
        self.recent.truncate(8);
        self.last = s;
    }

    /// Bundle folder: settings, then SIMILERA_BUNDLE, then folders next to the executable, else the program's own folder (B2-08: no
    /// developer-PC path is built in; a missing bundle is then reported by Check Environment and by "not found at <program folder>").
    pub fn bundle_dir(&self) -> PathBuf {
        let has = |p: &Path| p.join("xilinx").join("nextpnr-himbaechel.exe").fs_exists();
        if !self.bundle.is_empty() { return PathBuf::from(&self.bundle); }
        // SIMILERA Web: the samples, templates, packs and boards are pre-loaded under a fixed folder of the virtual file system
        if cfg!(target_arch = "wasm32") { return PathBuf::from(similera_core::fsx::mem::BUNDLE); }
        if let Ok(b) = std::env::var("SIMILERA_BUNDLE") { return PathBuf::from(b); }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                for c in [d.join("bundle"), d.join("similera-bundle"), d.to_path_buf(), d.join("..").join("similera-bundle")] { if has(&c) { return c; } }
            }
        }
        std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())).unwrap_or_default()
    }

    pub fn default_tool(&self, name: &str) -> PathBuf {
        let b = self.bundle_dir();
        match name {
            "nextpnr" => b.join("xilinx").join("nextpnr-himbaechel.exe"),
            "fpga-as" => b.join("xilinx").join("fpga-as.exe"),
            n => b.join("oss").join("bin").join(format!("{n}.exe")),
        }
    }

    pub fn tool(&self, name: &str) -> PathBuf {
        let i = TOOLS.iter().position(|x| *x == name).unwrap_or(0);
        if self.tools[i].is_empty() { self.default_tool(name) } else { PathBuf::from(&self.tools[i]) }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tests that set SIMILERA_CONFIG_DIR, which is process-wide, must not run at the same time (also used by main.rs max_pane_tests).
    pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// U-3a (D5): a new gui.cfg gives the ribbon; a saved toolbar choice stays; an unreadable value gives the ribbon.
    #[test]
    fn u3_default_bar_is_ribbon_for_a_new_gui_cfg() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-u3-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert_eq!(Config::default().bar, 2);
        assert_eq!(Config::load().bar, 2, "no gui.cfg: the ribbon");
        similera_core::fsx::create_dir_all(&d).unwrap();
        similera_core::fsx::write(d.join("gui.cfg"), "first_run_done=1\n").unwrap();
        assert_eq!(Config::load().bar, 2, "a gui.cfg without bar=");
        similera_core::fsx::write(d.join("gui.cfg"), "bar=1\n").unwrap();
        assert_eq!(Config::load().bar, 1, "a saved toolbar choice stays");
        similera_core::fsx::write(d.join("gui.cfg"), "bar=x\n").unwrap();
        assert_eq!(Config::load().bar, 2, "unreadable: the ribbon");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// U-4b: the New project defaults are saved as np_* keys and read back; unset values are not written; unknown starter or constraints
    /// texts fall back to the built-in choice.
    #[test]
    fn u4_defaults_round_trip_in_gui_cfg() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-u4b-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        let fresh = Config::load();
        assert_eq!(fresh.np, NewDefaults::default(), "a new gui.cfg: the built-in choices");
        let mut c = Config::default();
        c.np = NewDefaults { location: "C:\\Courses\\EEE 304".into(), board: "nexys_a7_50".into(), starter: "template".into(), example: "led4".into(), template: "fsm".into(), constraints: "none".into(), limits: vec![] };
        c.np.set_limit("runs_keep", Some(7)); c.np.set_limit("sim_vcd_cap_mb", Some(50)); c.np.set_limit("runs_keep", Some(9));
        c.save();
        let text = similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap();
        assert!(text.contains("np_location=C:\\Courses\\EEE 304\n") && text.contains("np_limit.runs_keep=9\n") && !text.contains("np_limit.board_vcd_cap_mb"), "{text}");
        assert_eq!(Config::load().np, c.np);
        // unreadable values: the built-in choice
        similera_core::fsx::write(d.join("gui.cfg"), "np_starter=blank\nnp_constraints=all\nnp_limit.runs_keep=lots\n").unwrap();
        let l = Config::load().np;
        assert!(l.starter.is_empty() && l.constraints.is_empty() && l.limit("runs_keep").is_none());
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// "Keep window on top" lasts for one run of the program (2026-12-26): a saved pin came back at every start, and the windows opened from the
    /// taskbar then stayed hidden behind SIMILERA. The choice is not written, and the pin_top=1 of a file from 1.0.0 or earlier is ignored.
    #[test]
    fn pin_on_top_is_not_kept_across_restarts() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-test-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert!(!Config::load().pin_top, "default is off");
        similera_core::fsx::create_dir_all(&d).unwrap();
        similera_core::fsx::write(d.join("gui.cfg"), "theme=light\npin_top=1\nui_scale=0.8\n").unwrap();
        let mut c = Config::load();
        assert!(!c.pin_top, "a pin saved by 1.0.0 is ignored");
        assert_eq!(c.ui_scale, 0.8, "the other settings of that file are kept");
        c.pin_top = true;
        c.save();
        assert!(!similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("pin_top"));
        assert!(!Config::load().pin_top, "off after a restart");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// GS-1 / GS-12 settings: the first-run page is shown until `first_run_done` is saved; the verbosity level is normal by default, saved, and an
    /// unknown saved text falls back to normal.
    #[test]
    fn first_run_and_verbosity_persist() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-gs1-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        let c0 = Config::load();
        assert!(!c0.first_run_done && c0.verbosity == "normal" && c0.level() == similera_core::verbosity::Level::Normal);
        let mut c = Config::load();
        c.first_run_done = true; c.verbosity = "verbose".into();
        c.save();
        let t = similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap();
        assert!(t.contains("first_run_done=1") && t.contains("verbosity=verbose"));
        let c2 = Config::load();
        assert!(c2.first_run_done && c2.level() == similera_core::verbosity::Level::Verbose);
        similera_core::fsx::write(d.join("gui.cfg"), "verbosity=loud\n").unwrap();
        assert_eq!(Config::load().level(), similera_core::verbosity::Level::Normal, "unknown text means normal");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// Loader backend (DEC-103/105): default auto; an old file without the key, an unknown value and each choice behave; the choice round-trips.
    #[test]
    fn loader_backend_default_round_trip_and_unknown_means_auto() {
        use similera_core::backend::Choice;
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-backend-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert_eq!(Config::load().backend(), Choice::Auto, "no file: auto");
        similera_core::fsx::write(d.join("gui.cfg"), "dark=1\nverbosity=normal\n").unwrap();
        assert_eq!(Config::load().backend(), Choice::Auto, "a settings file from before this setting: auto");
        for c in Choice::ALL {
            let mut cfg = Config::load();
            cfg.loader_backend = c.as_str().into();
            cfg.save();
            assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains(&format!("loader_backend={}", c.as_str())));
            assert_eq!(Config::load().backend(), c);
        }
        similera_core::fsx::write(d.join("gui.cfg"), "loader_backend=banana\n").unwrap();
        assert_eq!(Config::load().backend(), Choice::Auto, "unknown value: auto");
        assert_eq!(Config::load().loader_backend, "auto");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// GS-16 (1): editor size, family and font file survive a save and a load; 30 pt is not clamped to 28 (the old loader defect), and the loader
    /// limits are the slider's: 8 to 40.
    #[test]
    fn editor_font_settings_round_trip_and_the_clamp_is_8_to_40() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-gs16-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        let c0 = Config::load();
        assert!(c0.editor_font.is_empty() && c0.editor_font_path.is_empty() && !c0.log_follow && c0.editor_pt == 14.0, "defaults");
        let mut c = Config::load();
        c.editor_pt = 30.0; c.editor_font = "Consolas".into(); c.editor_font_path = "C:\\Windows\\Fonts\\consola.ttf".into(); c.log_follow = true;
        c.save();
        let t = similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap();
        assert!(t.contains("editor_pt=30") && t.contains("editor_font=Consolas") && t.contains("editor_font_path=C:\\Windows\\Fonts\\consola.ttf") && t.contains("log_follow=1"), "{t}");
        let c2 = Config::load();
        assert_eq!(c2.editor_pt, 30.0, "30 pt is not clamped to 28");
        assert_eq!((c2.editor_font.as_str(), c2.editor_font_path.as_str(), c2.log_follow), ("Consolas", "C:\\Windows\\Fonts\\consola.ttf", true));
        // a custom path with a space, and a path typed with a line break cannot split the key
        let mut c = Config::load();
        c.editor_font = "custom".into(); c.editor_font_path = "D:\\My Fonts\\a b.ttf\nlog_follow=0".into();
        c.save();
        let c3 = Config::load();
        assert_eq!(c3.editor_font_path, "D:\\My Fonts\\a b.ttf log_follow=0");
        assert!(c3.log_follow, "the injected line did not become a key");
        for (txt, want) in [("3", 8.0), ("8", 8.0), ("40", 40.0), ("99", 40.0), ("27.5", 27.5), ("nan", 14.0), ("inf", 14.0)] {
            similera_core::fsx::write(d.join("gui.cfg"), format!("editor_pt={txt}\n")).unwrap();
            assert_eq!(Config::load().editor_pt, want, "editor_pt={txt}");
        }
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// G-01: the simulation time limit is 60 s by default, 0 means no limit, and the saved value comes back after a restart.
    #[test]
    fn sim_timeout_defaults_to_60_s_and_persists() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-simto-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert_eq!(Config::load().sim_timeout_s, 60);
        let mut c = Config::load();
        c.sim_timeout_s = 0;
        c.save();
        assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("sim_timeout_s=0"));
        assert_eq!(Config::load().sim_timeout_s, 0, "0 = no limit is kept");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// The Pmod strip of Board Simulation is shown by default; folding it is saved (author 2026-12-11).
    #[test]
    fn board_strip_is_shown_by_default_and_folding_persists() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-strip-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert!(Config::load().board_strip, "default is shown");
        let mut c = Config::load(); c.board_strip = false; c.save();
        assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("board_strip=0"));
        assert!(!Config::load().board_strip, "restored after a restart");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// "Run lint automatically before synthesis" is a setting that is off by default and follows the saved choice.
    #[test]
    fn lint_auto_is_off_by_default_and_persists() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-lint-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert!(!Config::load().lint_auto, "default is off");
        let mut c = Config::load();
        c.lint_auto = true;
        c.save();
        assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("lint_auto=1"));
        assert!(Config::load().lint_auto, "restored after a restart");
        let mut c = Config::load();
        c.lint_auto = false;
        c.save();
        assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("lint_auto=0") && !Config::load().lint_auto, "off again");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    /// GS-15: split view is on by default (the flag of the spec is off by default; see GS15-NOTES.md), sync scrolling is off by default; both follow the saved choice.
    #[test]
    fn msgs_keep_defaults_off_and_persists() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-msgs-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        assert!(!Config::load().msgs_keep, "default: a new run replaces the step's earlier messages");
        assert!(!Config::load().lab_instructor, "default: the Lab panel hides the instructor's tools");
        let mut c = Config::load(); c.msgs_keep = true; c.save();
        assert!(similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap().contains("msgs_keep=1"));
        assert!(Config::load().msgs_keep, "restored after a restart");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn split_view_and_sync_scroll_persist() {
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("similera-cfg-split-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        let c0 = Config::load();
        assert!(c0.split_view && !c0.sync_scroll, "defaults: split view on, sync scrolling off");
        let mut c = Config::load();
        c.split_view = false; c.sync_scroll = true;
        c.save();
        let t = similera_core::fsx::read_to_string(d.join("gui.cfg")).unwrap();
        assert!(t.contains("split_view=0") && t.contains("sync_scroll=1"));
        let c2 = Config::load();
        assert!(!c2.split_view && c2.sync_scroll, "restored after a restart");
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }

    #[test]
    fn the_schematic_settings_round_trip_and_bad_values_are_ignored() {
        let d = std::env::temp_dir().join(format!("similera-cfg-schem-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var("SIMILERA_CONFIG_DIR", &d);
        let c0 = Config::load();
        assert_eq!((c0.schem_detail.as_str(), c0.schem_wheel_scroll, c0.schem_all_wires, c0.schem_cluster_cap), ("auto", false, false, 60), "defaults");
        let mut c = c0;
        c.schem_detail = "clusters".into(); c.schem_wheel_scroll = true; c.schem_all_wires = true; c.schem_cluster_cap = 90;
        c.save();
        let c1 = Config::load();
        assert_eq!((c1.schem_detail.as_str(), c1.schem_wheel_scroll, c1.schem_all_wires, c1.schem_cluster_cap), ("clusters", true, true, 90));
        // a hand-edited file with nonsense keeps the defaults of those keys; the cap is clamped
        similera_core::fsx::write(d.join("gui.cfg"), "schem_detail=sideways\nschem_cluster_cap=9999\nschem_wheel_scroll=maybe\n").unwrap();
        let c2 = Config::load();
        assert_eq!((c2.schem_detail.as_str(), c2.schem_cluster_cap, c2.schem_wheel_scroll), ("auto", 300, false));
        std::env::remove_var("SIMILERA_CONFIG_DIR");
        let _ = similera_core::fsx::remove_dir_all(&d);
    }}

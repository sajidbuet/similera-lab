// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Verbosity level of a run (spec 43, GS-12): `normal` is exactly today's command lines (no extra argument); `verbose` and `debug` add the
// arguments each tool has for more output. The level is a setting of the program (Settings > Flow, `--verbosity` of the CLI) and is recorded in
// run.json. Evidence of what each flag does: docs/research/measurements/gui-specs/probes/cons_volume_sap1.txt (SAP-1, one run each) and
// gs12/ (MINI-CPU, this module's measurement).
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub enum Level { #[default] Normal, Verbose, Debug }

pub const LEVELS: [Level; 3] = [Level::Normal, Level::Verbose, Level::Debug];

impl Level {
    pub fn as_str(self) -> &'static str { match self { Level::Normal => "normal", Level::Verbose => "verbose", Level::Debug => "debug" } }
    pub fn parse(s: &str) -> Option<Level> {
        match s.trim().to_ascii_lowercase().as_str() { "normal" | "0" => Some(Level::Normal), "verbose" | "1" => Some(Level::Verbose), "debug" | "2" => Some(Level::Debug), _ => None }
    }
    pub fn title(self) -> &'static str { match self { Level::Normal => "Normal", Level::Verbose => "Verbose", Level::Debug => "Debug" } }
    /// One line for the Settings page.
    pub fn blurb(self) -> &'static str {
        match self {
            Level::Normal => "What each tool prints by default.",
            Level::Verbose => "Time stamps on Yosys lines, nextpnr's verbose messages, Icarus Verilog and vvp progress messages.",
            Level::Debug => "As verbose, and nextpnr's full debug output: megabytes of text (3.4 MB against 91 KB for MINI-CPU); on a larger design the implementation step took about 4 times longer in one probe.",
        }
    }
}

impl fmt::Display for Level { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) } }

/// The extra arguments of `tool_id` (a registry id: `yosys`, `nextpnr-himbaechel`, `fpga-as`, `iverilog`, `vvp`, `openfpgaloader`) at `level`.
/// `normal` is always empty, so the command lines of a normal run are the ones recorded before this module existed.
pub fn args(tool_id: &str, level: Level) -> Vec<String> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match (tool_id, level) {
        (_, Level::Normal) => vec![],
        // Yosys prints everything by default; `-v <n>` and `-q` print less. More: a time stamp on every line (`-t`), and detailed timing at exit (`-d`).
        ("yosys", Level::Verbose) => v(&["-t"]),
        ("yosys", Level::Debug) => v(&["-t", "-d"]),
        // nextpnr: `-v` verbose output, `--debug` all debug output (placer and router included).
        ("nextpnr-himbaechel" | "nextpnr", Level::Verbose) => v(&["-v"]),
        ("nextpnr-himbaechel" | "nextpnr", Level::Debug) => v(&["--debug"]),
        // Icarus Verilog: `-v` prints the version of each phase; vvp `-v` prints progress messages.
        ("iverilog", _) => v(&["-v"]),
        ("vvp", _) => v(&["-v"]),
        // openFPGALoader: `--verbose-level 1` (verbose) and `2` (debug).
        ("openfpgaloader" | "openFPGALoader", Level::Verbose) => v(&["--verbose-level", "1"]),
        ("openfpgaloader" | "openFPGALoader", Level::Debug) => v(&["--verbose-level", "2"]),
        // fpga-as has no verbosity option (cons_fpgaas_help.txt)
        _ => vec![],
    }
}

/// What a level does for each tool, for the Settings page and the Tools view (own words; the flags are the ones in `args`).
pub fn table() -> Vec<(&'static str, [String; 3])> {
    ["yosys", "nextpnr-himbaechel", "fpga-as", "iverilog", "vvp", "openfpgaloader"].iter().map(|t| {
        let cell = |l: Level| { let a = args(t, l); if a.is_empty() { "(no extra argument)".to_string() } else { a.join(" ") } };
        (*t, [cell(Level::Normal), cell(Level::Verbose), cell(Level::Debug)])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_adds_nothing_for_any_tool() {
        for t in ["yosys", "nextpnr-himbaechel", "nextpnr", "fpga-as", "iverilog", "vvp", "openfpgaloader", "unknown"] { assert!(args(t, Level::Normal).is_empty(), "{t}"); }
    }
    #[test]
    fn verbose_and_debug_differ_for_the_tools_that_have_levels() {
        assert_eq!(args("yosys", Level::Verbose), ["-t"]);
        assert_eq!(args("yosys", Level::Debug), ["-t", "-d"]);
        assert_eq!(args("nextpnr-himbaechel", Level::Verbose), ["-v"]);
        assert_eq!(args("nextpnr-himbaechel", Level::Debug), ["--debug"]);
        assert!(args("fpga-as", Level::Debug).is_empty());
        assert_eq!(args("openfpgaloader", Level::Debug), ["--verbose-level", "2"]);
    }
    #[test]
    fn parse_and_names_round_trip() {
        for l in LEVELS { assert_eq!(Level::parse(l.as_str()), Some(l)); }
        assert_eq!(Level::parse(" Verbose "), Some(Level::Verbose));
        assert_eq!(Level::parse("loud"), None);
        assert_eq!(Level::default(), Level::Normal);
    }
}

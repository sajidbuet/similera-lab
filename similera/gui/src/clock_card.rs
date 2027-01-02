// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The clock period of the project's constraints file (spec 43, GS-7): one value, a period in ns or a frequency in MHz, bound to the `create_clock`
// line. The field itself is on the Constraints page of Edit Project (U-5, `ui_editproj`); what is left here is the `clock:` test hook of the shell
// (type a value and apply it at once, written through `Shell::save_xdc`) and `xdc_index`. The rewriting, the checks and the messages
// (CLK-001..003) are in `similera_core::clockcfg`.
#[cfg(test)] use similera_core::fsx::PathExt as _;   // SIMILERA Web: exists/is_dir/is_file/canonicalize through core::fsx (used by the tests)
use similera_core::clockcfg::{self, Unit};
use similera_core::project::{Kind, Project};

pub struct ClockCard {
    value: String,
    unit: Unit,
    status: Option<(bool, String)>,
}

impl Default for ClockCard {
    fn default() -> Self { ClockCard { value: String::new(), unit: Unit::Mhz, status: None } }
}

/// The constraints document of the project: the one named by the key `constraints`, else the first constraints file.
pub fn xdc_index(p: &Project) -> Option<usize> {
    p.get("constraints").and_then(|c| p.docs.iter().position(|d| d.name == c)).or_else(|| p.docs.iter().position(|d| d.kind == Kind::Constraint))
}

impl ClockCard {
    /// Test hook: a value as if typed (`clock:<value>[ ns|mhz]` lines of the SIMILERA_INJECT file); the shell then calls `apply`.
    pub fn test_cmd(&mut self, v: &str) {
        let mut it = v.split_whitespace();
        self.value = it.next().unwrap_or("").to_string();
        self.unit = match it.next() { Some("ns") => Unit::Ns, _ => Unit::Mhz };
    }

    pub fn state_line(&self) -> String { format!("clock[value={:?} unit={} status={:?}]", self.value, if self.unit == Unit::Ns { "ns" } else { "mhz" }, self.status.as_ref().map(|s| s.1.as_str())) }

    /// Applies the value to the constraints text: `Ok((document, new text))` (the same text when the period is already set) or the refusal.
    /// The outcome is kept for the state line.
    pub fn apply(&mut self, proj: &Project) -> Result<(usize, String), clockcfg::ClockError> {
        let r: Result<(usize, String), clockcfg::ClockError> = (|| {
            let i = xdc_index(proj).ok_or(clockcfg::ClockError::NoClock)?;
            if similera_core::board::is_cst(&proj.docs[i].name) { return Err(clockcfg::ClockError::NoClock); }   // no clock line in the pin file of this board
            let ns = clockcfg::parse_input(&self.value, self.unit)?;
            let text = clockcfg::set_period(&proj.docs[i].text, ns, clockcfg::guess_clock_port(proj).as_deref())?;
            Ok((i, text))
        })();
        self.status = Some(match &r {
            Ok((i, t)) => (false, if *t != proj.docs[*i].text { format!("{} rewritten and saved", proj.docs[*i].name) } else { "already set: nothing to change".into() }),
            Err(e) => (true, e.to_string()),
        });
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn led4_copy(tag: &str) -> Project {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("core").join("tests").join("fixtures").join("led4");
        let d: PathBuf = std::env::temp_dir().join(format!("similera-clockcard-{tag}-{}", std::process::id()));
        let _ = similera_core::fsx::remove_dir_all(&d);
        similera_core::fsx::create_dir_all(&d).unwrap();
        for e in similera_core::fsx::read_dir(&src).unwrap() { let e = e.unwrap(); if e.path().fs_is_file() { similera_core::fsx::copy(e.path(), d.join(e.file_name())).unwrap(); } }
        Project::load(&d).unwrap()
    }

    #[test]
    fn the_hook_value_rewrites_the_clock_line() {
        let mut proj = led4_copy("fill");
        let mut card = ClockCard::default();
        card.test_cmd("200 mhz");
        let (i, text) = card.apply(&proj).expect("a rewritten constraints text");
        assert_eq!(proj.docs[i].name, "led4.xdc");
        assert!(text.contains("create_clock -period 5.0 [get_ports clk]"));
        assert!(card.state_line().contains("rewritten"));
        // applying the same value again changes nothing
        proj.docs[i].text = text.clone();
        card.test_cmd("200 mhz");
        assert_eq!(card.apply(&proj).unwrap().1, text);
        assert!(card.state_line().contains("already set"));
    }

    #[test]
    fn units_convert_and_refusals_are_kept() {
        let mut proj = led4_copy("units");
        let mut card = ClockCard::default();
        card.test_cmd("12.5 ns");
        assert!(card.apply(&proj).unwrap().1.contains("-period 12.5 "));
        // a bad value gives CLK-002
        card.test_cmd("abc ns");
        assert_eq!(card.apply(&proj).err().unwrap().to_msg("10:00:00").id, "CLK-002");
        // two clocks give CLK-001
        let i = xdc_index(&proj).unwrap();
        proj.docs[i].text.push_str("create_clock -name other -period 20 [get_ports clk2]\n");
        card.test_cmd("100 mhz");
        assert_eq!(card.apply(&proj).err().unwrap().to_msg("10:00:00").id, "CLK-001");
    }
}
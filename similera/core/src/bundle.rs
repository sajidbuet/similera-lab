// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Tool bundle layout (docs/research/measurements/bundle/README.md): oss/bin, xilinx, data/chipdb, data/prjxray-db. Programs sit next to
// the DLLs they need, so no PATH is set.
use crate::fsx::PathExt as _;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Tools {
    pub root: PathBuf,
    pub yosys: PathBuf, pub iverilog: PathBuf, pub vvp: PathBuf, pub nextpnr: PathBuf, pub fpga_as: PathBuf, pub loader: PathBuf,
    pub chipdb_dir: PathBuf, pub prjxray: PathBuf,
}

/// The tool bundle in or beside the program's folder `d`: the first folder with the Xilinx place and route, else the first with Yosys (a bundle
/// for other families only).
pub fn beside(d: &Path) -> Option<PathBuf> {
    let c = [d.join("bundle"), d.join("similera-bundle"), d.to_path_buf(), d.join("..").join("similera-bundle")];
    c.iter().find(|c| has(c)).or_else(|| c.iter().find(|c| c.join("oss").join("bin").join("yosys.exe").fs_exists())).cloned()
}

fn has(p: &Path) -> bool { p.join("xilinx").join("nextpnr-himbaechel.exe").fs_exists() }

/// Bundle folder: explicit argument, then `SIMILERA_BUNDLE`, then folders next to the executable. `None` if none holds a bundle.
pub fn find(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit { return Some(p.to_path_buf()); }
    if let Ok(b) = std::env::var("SIMILERA_BUNDLE") { if !b.is_empty() { return Some(PathBuf::from(b)); } }
    let exe = std::env::current_exe().ok()?;
    beside(exe.parent()?)
}

impl Tools {
    pub fn from_bundle(b: &Path) -> Tools {
        let bin = b.join("oss").join("bin");
        Tools {
            root: b.to_path_buf(),
            yosys: bin.join("yosys.exe"), iverilog: bin.join("iverilog.exe"), vvp: bin.join("vvp.exe"), loader: bin.join("openFPGALoader.exe"),
            nextpnr: b.join("xilinx").join("nextpnr-himbaechel.exe"), fpga_as: b.join("xilinx").join("fpga-as.exe"),
            chipdb_dir: b.join("data").join("chipdb"), prjxray: b.join("data").join("prjxray-db").join("artix7"),
        }
    }
    pub fn chipdb(&self, device: &str) -> PathBuf { self.chipdb_dir.join(format!("chipdb-{device}.bin")) }
}

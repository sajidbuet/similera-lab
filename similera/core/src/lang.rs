// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Source language of a project file (no GUI types here; the highlighter that uses it lives in the GUI crate).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang { Verilog, Xdc, Schematic }

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// B2-09 (author 2026-12-19): no Windows error box. Every error reaches the person through SIMILERA (Messages, a panel, the CLI), never through a
// system dialog. Two parts:
// 1. `quiet_system_errors()`, called first in every program of SIMILERA: Windows' error mode of the process is set so that the loader's "System
//    Error" box (a missing or mismatched DLL), the critical-error box (no disk in a drive) and the "has stopped working" box are not shown. Child
//    processes inherit the error mode (Rust's Command does not pass CREATE_DEFAULT_ERROR_MODE), so the tools SIMILERA starts fail quietly too.
// 2. `exit_text()`: the NTSTATUS codes such a quiet failure ends with, in plain words, so the flow reports them in Messages.

/// Sets the process error mode (SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX); inherited by child processes.
/// Returns the mode now in force (0 off Windows).
pub fn quiet_system_errors() -> u32 {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" { fn SetErrorMode(mode: u32) -> u32; fn GetErrorMode() -> u32; }
        const MODE: u32 = 0x0001 | 0x0002 | 0x8000;
        unsafe {
            // SetErrorMode returns the old mode: keep its other bits
            let old = SetErrorMode(MODE);
            SetErrorMode(old | MODE);
            return GetErrorMode();
        }
    }
    #[allow(unreachable_code)]
    0
}

/// A plain-language reason for an exit code that means the program could not start or was ended by Windows (an NTSTATUS such as
/// 0xC0000135). `None` for ordinary exit codes (0, 1, 2, ...).
pub fn exit_text(tool: &str, rc: i32) -> Option<String> {
    let code = rc as u32;
    let (what, fix) = match code {
        0xC000_0135 => ("could not start: a DLL it needs was not found", "the tool bundle may be incomplete. Run Check Environment, or reinstall SIMILERA"),
        0xC000_0139 => ("could not start: a DLL it loaded is a different version (entry point not found)", "another program's DLL of the same name may be found first, or the tool bundle is incomplete. Run Check Environment, or reinstall SIMILERA"),
        0xC000_007B => ("could not start: one of its files is not a valid 64-bit Windows program or DLL", "the tool bundle may be damaged. Reinstall SIMILERA"),
        0xC000_0142 => ("could not start: a DLL failed to initialise", "close other programs and try again; if it repeats, reinstall SIMILERA"),
        0xC000_0005 => ("stopped with an access violation (it crashed)", "run the step again; if it repeats, keep the run folder and report it"),
        0xC000_00FD => ("stopped: its stack overflowed (it crashed)", "a very deep design hierarchy or recursion can cause this; run the step again, and if it repeats keep the run folder and report it"),
        0xC000_0409 => ("stopped: it detected an internal error and ended itself (it crashed)", "run the step again; if it repeats, keep the run folder and report it"),
        0xC000_0017 | 0xC000_012D => ("stopped: Windows had not enough memory for it", "close other programs, or shorten the simulation, and run the step again"),
        0xC000_013A => ("was stopped (Ctrl+C or Windows closing)", "run the step again"),
        0xC000_001D => ("stopped: it used a processor instruction this PC does not have", "this PC's processor may be too old for the bundled tools"),
        _ => return None,
    };
    Some(format!("{tool} {what} (Windows code 0x{code:08X}); {fix}."))
}

#[cfg(test)]
mod tests {
    #[test]
    fn startup_failures_are_explained_and_normal_codes_are_not() {
        let t = super::exit_text("yosys", 0xC000_0135u32 as i32).unwrap();
        assert!(t.starts_with("yosys could not start: a DLL it needs was not found") && t.contains("0xC0000135") && t.contains("Check Environment"), "{t}");
        assert!(super::exit_text("yosys", 0xC000_0139u32 as i32).unwrap().contains("entry point"));
        for rc in [0, 1, 2, 3, 255, -1] { assert!(super::exit_text("vvp", rc).is_none(), "{rc}"); }
    }

    #[test]
    #[cfg(windows)]
    fn error_mode_is_set_and_inherited_by_children() {
        let m = super::quiet_system_errors();
        assert_eq!(m & 0x8003, 0x8003, "mode {m:#x}");
    }
}

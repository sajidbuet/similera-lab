// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! Process facts that panic in a browser (SIMILERA Web, report 78). On wasm32-unknown-unknown `std::env::temp_dir()` and `std::process::id()`
//! panic ("not supported on this platform"; measured 2026-12-23: the first browser start stopped in `std::env::temp_dir`). These give the
//! same values as std on the desktop and fixed stand-ins in a browser, where file access fails with an ordinary error instead.

/// `std::env::temp_dir()` on the desktop; `/tmp` in a browser build.
pub fn temp_dir() -> std::path::PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    { std::env::temp_dir() }
    #[cfg(target_arch = "wasm32")]
    { std::path::PathBuf::from("/tmp") }
}

/// `std::process::id()` on the desktop; 1 in a browser build (one page is one process).
pub fn pid() -> u32 {
    #[cfg(not(target_arch = "wasm32"))]
    { std::process::id() }
    #[cfg(target_arch = "wasm32")]
    { 1 }
}

#[cfg(target_arch = "wasm32")]
mod js {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        pub type Date;
        #[wasm_bindgen(constructor)]
        pub fn new() -> Date;
        #[wasm_bindgen(method, js_name = getTimezoneOffset)]
        pub fn get_timezone_offset(this: &Date) -> f64;
    }
}

/// Seconds to add to UTC for the local time, where `timeutil::now` cannot ask the system for local time itself: in a browser (page or Worker)
/// the browser's time zone (`Date.getTimezoneOffset`, which is UTC minus local in minutes), so run folders, archive names and message times
/// are local as on the Windows desktop (ew9: they were UTC); 0 on the other desktop systems (unchanged).
pub fn local_offset_s() -> i64 {
    #[cfg(target_arch = "wasm32")]
    { -(js::Date::new().get_timezone_offset() as i64) * 60 }
    #[cfg(not(target_arch = "wasm32"))]
    { 0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_values_are_std() {
        assert_eq!(super::temp_dir(), std::env::temp_dir());
        assert_eq!(super::pid(), std::process::id());
    }
}

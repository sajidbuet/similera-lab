// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! Background work that also runs in a browser (SIMILERA Web, report 78). On the desktop `spawn` is `std::thread::spawn` (the handle is not kept,
//! as at every call site that uses it). In a browser build (wasm32) there are no threads: `std::thread::spawn` panics there, so the closure runs
//! at once on the caller's thread and its result reaches the caller through the same channel or shared slot as on the desktop. A job that waits
//! for the window (a loop until Stop) must therefore not be started in a browser; jobs that run tools are not offered there.

/// Runs `f` in the background: a new thread on the desktop, inline in a browser.
pub fn spawn<F: FnOnce() + Send + 'static>(f: F) {
    #[cfg(not(target_arch = "wasm32"))]
    { std::thread::spawn(f); }
    #[cfg(target_arch = "wasm32")]
    f();
}

/// Whether `spawn` makes a real thread (false in a browser build).
pub const THREADS: bool = !cfg!(target_arch = "wasm32");

#[cfg(test)]
mod tests {
    #[test]
    fn spawned_work_delivers_its_result() {
        let (tx, rx) = std::sync::mpsc::channel();
        super::spawn(move || { let _ = tx.send(6 * 7); });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(42));
        assert!(super::THREADS);
    }
}

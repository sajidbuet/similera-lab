//! SIMILERA's own part of the live runs with Celox, ported from `web/js/fast` (phase 9h, report 87). No dependencies: Celox and the WebAssembly
//! runtime are in the program that uses this library.
//! Copyright (c) 2026 Sajid Muhaimin Choudhury. Licensed under the Apache License, Version 2.0.
pub mod accept;   // accept.js: may this design run in the engine?
pub mod prep;     // prep.js: the source preparation
pub mod testbench; // board.js: readTestbench, portsOf
pub mod wasm;     // wasm.js: reading and writing WebAssembly
pub mod simplify; // simplify.js
pub mod skip;     // skip.js
pub mod fuse;     // fuse.js
pub mod module;   // engine.js: start(), up to the bytes of the loop's module
pub mod vga;      // vga.js

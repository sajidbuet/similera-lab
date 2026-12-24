// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! File access for the core crate (report 78, architecture row "Files: core::fsx").
//!
//! Desktop (every target but `wasm32`): the items here are `std::fs` itself, re-exported, plus a few helpers that forward to `std`,
//! so the desktop build behaves exactly as before.
//!
//! WebAssembly: the same names, served by the in-memory file system in [`mem`] (one per page, [`mem::global`]). The web front end
//! pre-loads the embedded files at start-up ([`preload`]) and saves or loads the whole tree to browser storage with [`snapshot`] and
//! [`restore`]. The temporary folder is `/tmp`, the working folder `/home`.
//!
//! Use `crate::fsx::read(..)` where the code used `std::fs::read(..)`. `Path::exists`, `is_file`, `is_dir`, `canonicalize` and `metadata`
//! go to the real file system on every target; use [`PathExt`] (`p.fs_exists()`, ...) or the free functions here instead.

pub mod mem;

use std::io;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::{
    canonicalize, copy, create_dir, create_dir_all, metadata, read, read_dir, read_to_string, remove_dir, remove_dir_all, remove_file, rename,
    symlink_metadata, write, DirEntry, File, FileType, Metadata, OpenOptions, ReadDir,
};

#[cfg(target_arch = "wasm32")]
pub use wasm::*;

/// True when the path names a file or folder (`Path::exists` on the desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn exists<P: AsRef<Path>>(p: P) -> bool { p.as_ref().exists() }
/// True when the path names a folder (`Path::is_dir` on the desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn is_dir<P: AsRef<Path>>(p: P) -> bool { p.as_ref().is_dir() }
/// True when the path names a file (`Path::is_file` on the desktop).
#[cfg(not(target_arch = "wasm32"))]
pub fn is_file<P: AsRef<Path>>(p: P) -> bool { p.as_ref().is_file() }
/// The temporary folder: `std::env::temp_dir()` on the desktop, `/tmp` in the browser.
#[cfg(not(target_arch = "wasm32"))]
pub fn temp_dir() -> PathBuf { std::env::temp_dir() }
/// The working folder: `std::env::current_dir()` on the desktop, `/home` (or the folder set with `set_current_dir`) in the browser.
#[cfg(not(target_arch = "wasm32"))]
pub fn current_dir() -> io::Result<PathBuf> { std::env::current_dir() }

/// `Path` methods that touch the file system, routed through `fsx` (the inherent `Path` methods always use the real file system).
pub trait PathExt {
    fn fs_exists(&self) -> bool;
    fn fs_is_dir(&self) -> bool;
    fn fs_is_file(&self) -> bool;
    fn fs_canonicalize(&self) -> io::Result<PathBuf>;
    fn fs_metadata(&self) -> io::Result<Metadata>;
}

impl PathExt for Path {
    fn fs_exists(&self) -> bool { exists(self) }
    fn fs_is_dir(&self) -> bool { is_dir(self) }
    fn fs_is_file(&self) -> bool { is_file(self) }
    fn fs_canonicalize(&self) -> io::Result<PathBuf> { canonicalize(self) }
    fn fs_metadata(&self) -> io::Result<Metadata> { metadata(self) }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::mem::{self, global};
    use std::io;
    use std::path::{Path, PathBuf};

    pub use mem::{DirEntry, File, FileType, Metadata, OpenOptions, ReadDir};

    pub fn read<P: AsRef<Path>>(p: P) -> io::Result<Vec<u8>> { global().read(p.as_ref()) }
    pub fn read_to_string<P: AsRef<Path>>(p: P) -> io::Result<String> { global().read_to_string(p.as_ref()) }
    pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(p: P, c: C) -> io::Result<()> { global().write(p.as_ref(), c.as_ref()) }
    pub fn create_dir<P: AsRef<Path>>(p: P) -> io::Result<()> { global().create_dir(p.as_ref()) }
    pub fn create_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> { global().create_dir_all(p.as_ref()) }
    pub fn remove_file<P: AsRef<Path>>(p: P) -> io::Result<()> { global().remove_file(p.as_ref()) }
    pub fn remove_dir<P: AsRef<Path>>(p: P) -> io::Result<()> { global().remove_dir(p.as_ref()) }
    pub fn remove_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> { global().remove_dir_all(p.as_ref()) }
    pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(a: P, b: Q) -> io::Result<()> { global().rename(a.as_ref(), b.as_ref()) }
    pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(a: P, b: Q) -> io::Result<u64> { global().copy(a.as_ref(), b.as_ref()) }
    pub fn metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> { global().metadata(p.as_ref()) }
    /// No links in the virtual file system: the same as `metadata`.
    pub fn symlink_metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> { global().metadata(p.as_ref()) }
    pub fn canonicalize<P: AsRef<Path>>(p: P) -> io::Result<PathBuf> { global().canonicalize(p.as_ref()) }
    pub fn read_dir<P: AsRef<Path>>(p: P) -> io::Result<ReadDir> { global().read_dir(p.as_ref()) }
    pub fn exists<P: AsRef<Path>>(p: P) -> bool { global().exists(p.as_ref()) }
    pub fn is_dir<P: AsRef<Path>>(p: P) -> bool { global().is_dir(p.as_ref()) }
    pub fn is_file<P: AsRef<Path>>(p: P) -> bool { global().is_file(p.as_ref()) }
    pub fn temp_dir() -> PathBuf { PathBuf::from(mem::TMP) }
    pub fn current_dir() -> io::Result<PathBuf> { Ok(global().current_dir()) }
    pub fn set_current_dir<P: AsRef<Path>>(p: P) -> io::Result<()> { global().set_current_dir(p.as_ref()) }

    /// Adds embedded files (samples, templates, board and device packs, explanations) at start-up; parents are created.
    pub fn preload<'a, I: IntoIterator<Item = (&'a str, &'a [u8])>>(files: I) -> io::Result<()> { global().preload(files) }
    /// Every file and folder (folders end with `/`), sorted by path, for saving to browser storage.
    pub fn snapshot() -> Vec<(String, Vec<u8>)> { global().snapshot() }
    /// Replaces the whole virtual file system with a snapshot.
    pub fn restore(entries: Vec<(String, Vec<u8>)>) -> io::Result<()> { global().restore(entries) }
    /// Sets the clock for modification times (milliseconds since 1970), e.g. one that reads `Date.now()`.
    pub fn set_clock(clock: fn() -> u64) { global().set_clock(clock) }
}

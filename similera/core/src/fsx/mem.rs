// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
//! An in-memory virtual file system with the shape of `std::fs` (report 78, "Files: core::fsx").
//!
//! It is the back end of `crate::fsx` in the WebAssembly build. It is compiled on every target so that its tests run with a normal
//! `cargo test`; the desktop build does not use it otherwise.
//!
//! Model: paths are normalised to absolute strings with `/` separators (`\` is read as `/`, `.` and `..` are resolved, a relative
//! path is taken from the working folder, `/home` by default). A node is a file (bytes) or a folder; `/` is always a folder.
//! Writing a file needs its parent folder, as `std::fs::write` does; `preload` and `restore` create the parents themselves.
//! There are no links. Times come from a clock that the web front end can set (`set_clock`, milliseconds since 1970); by default a
//! counter that only goes up, so "newer than" comparisons still work.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The fixed folders of the virtual file system: the temporary folder and the working ("home") folder.
pub const TMP: &str = "/tmp";
pub const HOME: &str = "/home";
/// SIMILERA Web: the read-only install folder (samples, templates, packs, boards) that the web front end pre-loads; the settings folder.
pub const BUNDLE: &str = "/bundle";
pub const SETTINGS: &str = "/home/similera";

#[derive(Clone, Debug)]
enum Node { File { data: Vec<u8>, mtime: u64 }, Dir { mtime: u64 } }

impl Node {
    fn mtime(&self) -> u64 { match self { Node::File { mtime, .. } | Node::Dir { mtime } => *mtime } }
    fn meta(&self) -> Metadata { match self { Node::File { data, mtime } => Metadata { len: data.len() as u64, dir: false, mtime: *mtime }, Node::Dir { mtime } => Metadata { len: 0, dir: true, mtime: *mtime } } }
}

struct Inner { nodes: BTreeMap<String, Node>, counter: u64, clock: Option<fn() -> u64>, cwd: String }

impl Inner {
    fn now(&mut self) -> u64 {
        self.counter += 1;
        match self.clock { Some(c) => c().max(self.counter), None => self.counter }
    }
    fn get(&self, p: &str) -> Option<&Node> { self.nodes.get(p) }
    fn is_dir(&self, p: &str) -> bool { matches!(self.get(p), Some(Node::Dir { .. })) }
    /// The parent of `p` must be a folder (std::fs gives NotFound when it is missing).
    fn need_parent(&self, p: &str) -> io::Result<()> {
        match parent(p) {
            None => Ok(()),
            Some(q) => match self.get(q) { Some(Node::Dir { .. }) => Ok(()), Some(Node::File { .. }) => Err(err(ErrorKind::NotADirectory, q)), None => Err(err(ErrorKind::NotFound, q)) },
        }
    }
    /// Creates every missing folder up to and including `p` (used by create_dir_all, preload and restore).
    fn mkdirs(&mut self, p: &str) -> io::Result<()> {
        let mut cur = String::new();
        for c in p.split('/').filter(|c| !c.is_empty()) {
            cur.push('/');
            cur.push_str(c);
            match self.get(&cur) {
                Some(Node::Dir { .. }) => {}
                Some(Node::File { .. }) => return Err(err(ErrorKind::NotADirectory, &cur)),
                None => { let t = self.now(); self.nodes.insert(cur.clone(), Node::Dir { mtime: t }); }
            }
        }
        Ok(())
    }
    /// Every node strictly below the folder `p`.
    fn below(&self, p: &str) -> Vec<String> {
        let pre = if p == "/" { "/".to_string() } else { format!("{p}/") };
        self.nodes.range(pre.clone()..).take_while(|(k, _)| k.starts_with(&pre)).filter(|(k, _)| k.len() > pre.len()).map(|(k, _)| k.clone()).collect()
    }
    fn put_file(&mut self, p: &str, data: Vec<u8>) -> io::Result<()> {
        if self.is_dir(p) { return Err(err(ErrorKind::IsADirectory, p)); }
        self.need_parent(p)?;
        let t = self.now();
        self.nodes.insert(p.to_string(), Node::File { data, mtime: t });
        Ok(())
    }
}

fn err(kind: ErrorKind, p: &str) -> io::Error { io::Error::new(kind, format!("{p}: {}", kind)) }

fn parent(p: &str) -> Option<&str> {
    if p == "/" { return None; }
    match p.rfind('/') { Some(0) => Some("/"), Some(i) => Some(&p[..i]), None => None }
}

fn name_of(p: &str) -> &str { p.rsplit('/').next().unwrap_or("") }

/// Normalises a path to the absolute `/a/b` form against the working folder `cwd`.
pub fn normalise(p: &Path, cwd: &str) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let full = if s.starts_with('/') { s } else { format!("{cwd}/{s}") };
    let mut parts: Vec<&str> = Vec::new();
    for c in full.split('/') {
        match c { "" | "." => {} ".." => { parts.pop(); } x => parts.push(x) }
    }
    if parts.is_empty() { "/".into() } else { format!("/{}", parts.join("/")) }
}

/// A handle to one virtual file system; clones share the same files.
#[derive(Clone)]
pub struct Vfs(Arc<Mutex<Inner>>);

impl Default for Vfs { fn default() -> Self { Self::new() } }

impl Vfs {
    /// An empty file system with `/`, `/tmp` and `/home`; the working folder is `/home`.
    pub fn new() -> Vfs {
        let v = Vfs(Arc::new(Mutex::new(Inner { nodes: BTreeMap::new(), counter: 0, clock: None, cwd: HOME.into() })));
        v.reset_base();
        v
    }
    fn reset_base(&self) {
        let mut g = self.lock();
        let t = g.now();
        g.nodes.insert("/".into(), Node::Dir { mtime: t });
        let _ = g.mkdirs(TMP);
        let _ = g.mkdirs(HOME);
    }
    fn lock(&self) -> MutexGuard<'_, Inner> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    fn norm(&self, p: &Path) -> String { let cwd = self.lock().cwd.clone(); normalise(p, &cwd) }

    /// Sets the clock used for modification times (milliseconds since 1970-01-01), e.g. `Date.now()` in the browser.
    pub fn set_clock(&self, clock: fn() -> u64) { self.lock().clock = Some(clock); }
    /// The working folder that relative paths start from.
    pub fn current_dir(&self) -> PathBuf { PathBuf::from(self.lock().cwd.clone()) }
    pub fn set_current_dir(&self, p: &Path) -> io::Result<()> {
        let n = self.norm(p);
        let mut g = self.lock();
        if !g.is_dir(&n) { return Err(err(ErrorKind::NotFound, &n)); }
        g.cwd = n;
        Ok(())
    }

    pub fn read(&self, p: &Path) -> io::Result<Vec<u8>> {
        let n = self.norm(p);
        match self.lock().get(&n) { Some(Node::File { data, .. }) => Ok(data.clone()), Some(Node::Dir { .. }) => Err(err(ErrorKind::IsADirectory, &n)), None => Err(err(ErrorKind::NotFound, &n)) }
    }
    pub fn read_to_string(&self, p: &Path) -> io::Result<String> {
        String::from_utf8(self.read(p)?).map_err(|_| io::Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8"))
    }
    pub fn write(&self, p: &Path, data: &[u8]) -> io::Result<()> { let n = self.norm(p); self.lock().put_file(&n, data.to_vec()) }
    pub fn create_dir(&self, p: &Path) -> io::Result<()> {
        let n = self.norm(p);
        let mut g = self.lock();
        if g.get(&n).is_some() { return Err(err(ErrorKind::AlreadyExists, &n)); }
        g.need_parent(&n)?;
        let t = g.now();
        g.nodes.insert(n, Node::Dir { mtime: t });
        Ok(())
    }
    pub fn create_dir_all(&self, p: &Path) -> io::Result<()> { let n = self.norm(p); self.lock().mkdirs(&n) }
    pub fn remove_file(&self, p: &Path) -> io::Result<()> {
        let n = self.norm(p);
        let mut g = self.lock();
        match g.get(&n) { Some(Node::File { .. }) => { g.nodes.remove(&n); g.counter += 1; Ok(()) } Some(Node::Dir { .. }) => Err(err(ErrorKind::IsADirectory, &n)), None => Err(err(ErrorKind::NotFound, &n)) }
    }
    pub fn remove_dir(&self, p: &Path) -> io::Result<()> {
        let n = self.norm(p);
        let mut g = self.lock();
        match g.get(&n) {
            Some(Node::Dir { .. }) if n == "/" => Err(err(ErrorKind::PermissionDenied, &n)),
            Some(Node::Dir { .. }) if !g.below(&n).is_empty() => Err(err(ErrorKind::DirectoryNotEmpty, &n)),
            Some(Node::Dir { .. }) => { g.nodes.remove(&n); g.counter += 1; Ok(()) }
            Some(Node::File { .. }) => Err(err(ErrorKind::NotADirectory, &n)),
            None => Err(err(ErrorKind::NotFound, &n)),
        }
    }
    pub fn remove_dir_all(&self, p: &Path) -> io::Result<()> {
        let n = self.norm(p);
        let mut g = self.lock();
        match g.get(&n) {
            Some(Node::Dir { .. }) if n == "/" => Err(err(ErrorKind::PermissionDenied, &n)),
            Some(Node::Dir { .. }) => { for k in g.below(&n) { g.nodes.remove(&k); } g.nodes.remove(&n); g.counter += 1; Ok(()) }
            Some(Node::File { .. }) => Err(err(ErrorKind::NotADirectory, &n)),
            None => Err(err(ErrorKind::NotFound, &n)),
        }
    }
    /// Renames a file or a folder (with everything below it). Like `std::fs::rename` on Unix: a file replaces a file, a folder
    /// replaces an empty folder.
    pub fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let (a, b) = (self.norm(from), self.norm(to));
        let mut g = self.lock();
        let Some(src) = g.get(&a).cloned() else { return Err(err(ErrorKind::NotFound, &a)) };
        if a == b { return Ok(()); }
        if a == "/" { return Err(err(ErrorKind::PermissionDenied, &a)); }
        g.need_parent(&b)?;
        match (&src, g.get(&b)) {
            (Node::File { .. }, Some(Node::Dir { .. })) => return Err(err(ErrorKind::IsADirectory, &b)),
            (Node::Dir { .. }, Some(Node::File { .. })) => return Err(err(ErrorKind::NotADirectory, &b)),
            (Node::Dir { .. }, Some(Node::Dir { .. })) if !g.below(&b).is_empty() => return Err(err(ErrorKind::DirectoryNotEmpty, &b)),
            _ => {}
        }
        if matches!(src, Node::Dir { .. }) && b.starts_with(&format!("{a}/")) { return Err(err(ErrorKind::InvalidInput, &b)); }
        let moved: Vec<(String, Node)> = g.below(&a).into_iter().map(|k| { let v = g.nodes.remove(&k).unwrap(); (format!("{b}{}", &k[a.len()..]), v) }).collect();
        g.nodes.remove(&a);
        g.nodes.insert(b, src);
        g.nodes.extend(moved);
        g.counter += 1;
        Ok(())
    }
    /// Copies a file's bytes; returns the number of bytes copied.
    pub fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        let data = self.read(from)?;
        let n = data.len() as u64;
        let b = self.norm(to);
        self.lock().put_file(&b, data)?;
        Ok(n)
    }
    pub fn metadata(&self, p: &Path) -> io::Result<Metadata> {
        let n = self.norm(p);
        self.lock().get(&n).map(Node::meta).ok_or_else(|| err(ErrorKind::NotFound, &n))
    }
    /// The normalised absolute path of an existing node.
    pub fn canonicalize(&self, p: &Path) -> io::Result<PathBuf> {
        let n = self.norm(p);
        if self.lock().get(&n).is_some() { Ok(PathBuf::from(n)) } else { Err(err(ErrorKind::NotFound, &n)) }
    }
    pub fn exists(&self, p: &Path) -> bool { let n = self.norm(p); self.lock().get(&n).is_some() }
    pub fn is_dir(&self, p: &Path) -> bool { let n = self.norm(p); self.lock().is_dir(&n) }
    pub fn is_file(&self, p: &Path) -> bool { let n = self.norm(p); matches!(self.lock().get(&n), Some(Node::File { .. })) }
    /// The entries of a folder, sorted by name (stable order, unlike the desktop).
    pub fn read_dir(&self, p: &Path) -> io::Result<ReadDir> {
        let n = self.norm(p);
        let g = self.lock();
        match g.get(&n) { Some(Node::Dir { .. }) => {} Some(Node::File { .. }) => return Err(err(ErrorKind::NotADirectory, &n)), None => return Err(err(ErrorKind::NotFound, &n)) }
        let pre = if n == "/" { "/".to_string() } else { format!("{n}/") };
        // Direct children only: no further '/' after the prefix. BTreeMap order of full paths is not name order ("a/b" < "a/b.c" < "a/b/x"
        // but "a/b-c" < "a/b/x"), so sort the names.
        let mut v: Vec<DirEntry> = g.nodes.range(pre.clone()..).take_while(|(k, _)| k.starts_with(&pre)).filter(|(k, _)| k.len() > pre.len() && !k[pre.len()..].contains('/'))
            .map(|(k, node)| DirEntry { path: PathBuf::from(k), name: name_of(k).into(), meta: node.meta() }).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(ReadDir(v.into_iter()))
    }

    /// Opens a file with the given options (`File::open`, `File::create` and `OpenOptions::open` use the global file system).
    pub fn open_with(&self, p: &Path, o: &OpenOptions) -> io::Result<File> {
        let n = self.norm(p);
        let g = self.lock();
        let writable = o.write || o.append;
        if !o.read && !writable { return Err(io::Error::new(ErrorKind::InvalidInput, "neither read nor write access was asked for")); }
        if (o.create || o.create_new || o.truncate) && !writable { return Err(io::Error::new(ErrorKind::InvalidInput, "create or truncate needs write access")); }
        let buf = match g.get(&n) {
            Some(Node::Dir { .. }) => return Err(err(ErrorKind::IsADirectory, &n)),
            Some(Node::File { .. }) if o.create_new => return Err(err(ErrorKind::AlreadyExists, &n)),
            Some(Node::File { data, .. }) => if o.truncate { Vec::new() } else { data.clone() },
            None if o.create || o.create_new => { g.need_parent(&n)?; Vec::new() }
            None => return Err(err(ErrorKind::NotFound, &n)),
        };
        let created = g.get(&n).is_none();
        drop(g);
        let f = File { vfs: self.clone(), path: n, read: o.read, write: writable, append: o.append, st: Mutex::new(Buf { data: buf, pos: 0, dirty: created || o.truncate }) };
        f.commit()?;
        Ok(f)
    }

    /// Adds files (and their parent folders) without removing anything: embedded samples, templates, packs at start-up.
    pub fn preload<'a, I: IntoIterator<Item = (&'a str, &'a [u8])>>(&self, files: I) -> io::Result<()> {
        let cwd = self.lock().cwd.clone();
        let mut g = self.lock();
        for (p, data) in files {
            let n = normalise(Path::new(p), &cwd);
            if let Some(q) = parent(&n) { g.mkdirs(q)?; }
            g.put_file(&n, data.to_vec())?;
        }
        Ok(())
    }
    /// Every file and folder, sorted by path, for saving to browser storage. A folder is listed as its path with a trailing `/` and no bytes.
    pub fn snapshot(&self) -> Vec<(String, Vec<u8>)> {
        self.lock().nodes.iter().filter(|(k, _)| k.as_str() != "/").map(|(k, v)| match v { Node::File { data, .. } => (k.clone(), data.clone()), Node::Dir { .. } => (format!("{k}/"), Vec::new()) }).collect()
    }
    /// A number that grows with every change (write, new folder, remove, rename): the web front end saves to browser storage only when it moved.
    pub fn generation(&self) -> u64 { self.lock().counter }
    /// Like `snapshot`, but only the nodes at or below the folder `root` (e.g. `/home`, the part that is kept in browser storage).
    pub fn snapshot_under(&self, root: &str) -> Vec<(String, Vec<u8>)> {
        let r = normalise(Path::new(root), HOME);
        let pre = if r == "/" { r.clone() } else { format!("{r}/") };
        self.lock().nodes.iter().filter(|(k, _)| k.as_str() != "/" && (**k == r || k.starts_with(&pre))).map(|(k, v)| match v { Node::File { data, .. } => (k.clone(), data.clone()), Node::Dir { .. } => (format!("{k}/"), Vec::new()) }).collect()
    }
    /// Replaces the whole file system with a snapshot (same format as `snapshot`); `/tmp` and `/home` are always there afterwards.
    pub fn restore(&self, entries: Vec<(String, Vec<u8>)>) -> io::Result<()> {
        self.lock().nodes.clear();
        self.reset_base();
        let cwd = self.lock().cwd.clone();
        let mut g = self.lock();
        for (p, data) in entries {
            let n = normalise(Path::new(&p), &cwd);
            if p.ends_with('/') { g.mkdirs(&n)?; } else { if let Some(q) = parent(&n) { g.mkdirs(q)?; } g.put_file(&n, data)?; }
        }
        if !g.is_dir(&g.cwd.clone()) { g.cwd = HOME.into(); }
        Ok(())
    }
}

/// The file system that `crate::fsx` uses in the WebAssembly build (one per page).
pub fn global() -> &'static Vfs { static G: OnceLock<Vfs> = OnceLock::new(); G.get_or_init(Vfs::new) }

/// Like `std::fs::Metadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata { len: u64, dir: bool, mtime: u64 }

impl Metadata {
    pub fn len(&self) -> u64 { self.len }
    pub fn is_dir(&self) -> bool { self.dir }
    pub fn is_file(&self) -> bool { !self.dir }
    pub fn is_symlink(&self) -> bool { false }
    pub fn file_type(&self) -> FileType { FileType { dir: self.dir } }
    pub fn modified(&self) -> io::Result<SystemTime> { Ok(UNIX_EPOCH + Duration::from_millis(self.mtime)) }
    pub fn accessed(&self) -> io::Result<SystemTime> { self.modified() }
    pub fn created(&self) -> io::Result<SystemTime> { self.modified() }
}

/// Like `std::fs::FileType` (no links in the virtual file system).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileType { dir: bool }

impl FileType {
    pub fn is_dir(&self) -> bool { self.dir }
    pub fn is_file(&self) -> bool { !self.dir }
    pub fn is_symlink(&self) -> bool { false }
}

/// Like `std::fs::DirEntry`: a snapshot taken when the folder was read.
#[derive(Clone, Debug)]
pub struct DirEntry { path: PathBuf, name: OsString, meta: Metadata }

impl DirEntry {
    pub fn path(&self) -> PathBuf { self.path.clone() }
    pub fn file_name(&self) -> OsString { self.name.clone() }
    pub fn file_type(&self) -> io::Result<FileType> { Ok(self.meta.file_type()) }
    pub fn metadata(&self) -> io::Result<Metadata> { Ok(self.meta) }
}

/// Like `std::fs::ReadDir`: entries sorted by name.
#[derive(Debug)]
pub struct ReadDir(std::vec::IntoIter<DirEntry>);

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;
    fn next(&mut self) -> Option<Self::Item> { self.0.next().map(Ok) }
}

/// Like `std::fs::OpenOptions`.
#[derive(Clone, Debug, Default)]
pub struct OpenOptions { read: bool, write: bool, append: bool, truncate: bool, create: bool, create_new: bool }

impl OpenOptions {
    pub fn new() -> OpenOptions { OpenOptions::default() }
    pub fn read(&mut self, v: bool) -> &mut Self { self.read = v; self }
    pub fn write(&mut self, v: bool) -> &mut Self { self.write = v; self }
    pub fn append(&mut self, v: bool) -> &mut Self { self.append = v; self }
    pub fn truncate(&mut self, v: bool) -> &mut Self { self.truncate = v; self }
    pub fn create(&mut self, v: bool) -> &mut Self { self.create = v; self }
    pub fn create_new(&mut self, v: bool) -> &mut Self { self.create_new = v; self }
    /// Opens in the global file system.
    pub fn open<P: AsRef<Path>>(&self, p: P) -> io::Result<File> { global().open_with(p.as_ref(), self) }
}

/// Like `std::fs::File`: the bytes are held in a buffer and written back to the file system on `flush`, `sync_all` and drop.
/// As with `std::fs::File`, `set_len`, `sync_all` and `metadata` take `&self`, and `&File` is also `Read`, `Write` and `Seek`.
pub struct File { vfs: Vfs, path: String, read: bool, write: bool, append: bool, st: Mutex<Buf> }

#[derive(Default)]
struct Buf { data: Vec<u8>, pos: u64, dirty: bool }

impl File {
    pub fn open<P: AsRef<Path>>(p: P) -> io::Result<File> { OpenOptions::new().read(true).open(p) }
    pub fn create<P: AsRef<Path>>(p: P) -> io::Result<File> { OpenOptions::new().write(true).create(true).truncate(true).open(p) }
    pub fn options() -> OpenOptions { OpenOptions::new() }
    fn st(&self) -> MutexGuard<'_, Buf> { self.st.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn metadata(&self) -> io::Result<Metadata> {
        let len = self.st().data.len() as u64;
        let mtime = self.vfs.lock().get(&self.path).map_or(0, Node::mtime);
        Ok(Metadata { len, dir: false, mtime })
    }
    pub fn set_len(&self, n: u64) -> io::Result<()> {
        if !self.write { return Err(io::Error::new(ErrorKind::PermissionDenied, "the file is not open for writing")); }
        let n = usize::try_from(n).map_err(|_| io::Error::new(ErrorKind::InvalidInput, "file too large"))?;
        let mut s = self.st();
        s.data.resize(n, 0);
        s.dirty = true;
        Ok(())
    }
    pub fn sync_all(&self) -> io::Result<()> { self.commit() }
    pub fn sync_data(&self) -> io::Result<()> { self.commit() }
    /// Writes the buffer back to the file system if it changed.
    fn commit(&self) -> io::Result<()> {
        let mut s = self.st();
        if !s.dirty { return Ok(()); }
        let mut g = self.vfs.lock();
        let t = g.now();
        match g.nodes.get_mut(&self.path) {
            Some(Node::File { data, mtime }) => { *data = s.data.clone(); *mtime = t; }
            Some(Node::Dir { .. }) => return Err(err(ErrorKind::IsADirectory, &self.path)),
            None => g.put_file(&self.path, s.data.clone())?,
        }
        s.dirty = false;
        Ok(())
    }
    fn read_bytes(&self, out: &mut [u8]) -> io::Result<usize> {
        if !self.read { return Err(io::Error::new(ErrorKind::PermissionDenied, "the file is not open for reading")); }
        let mut s = self.st();
        let start = (s.pos as usize).min(s.data.len());
        let n = out.len().min(s.data.len() - start);
        out[..n].copy_from_slice(&s.data[start..start + n]);
        s.pos += n as u64;
        Ok(n)
    }
    fn write_bytes(&self, data: &[u8]) -> io::Result<usize> {
        if !self.write { return Err(io::Error::new(ErrorKind::PermissionDenied, "the file is not open for writing")); }
        let mut s = self.st();
        if self.append { s.pos = s.data.len() as u64; }
        let start = s.pos as usize;
        if s.data.len() < start { s.data.resize(start, 0); }
        let over = (s.data.len() - start).min(data.len());
        s.data[start..start + over].copy_from_slice(&data[..over]);
        s.data.extend_from_slice(&data[over..]);
        s.pos += data.len() as u64;
        s.dirty = true;
        Ok(data.len())
    }
    fn seek_to(&self, to: SeekFrom) -> io::Result<u64> {
        let mut s = self.st();
        let p = match to { SeekFrom::Start(n) => Some(n), SeekFrom::End(d) => (s.data.len() as u64).checked_add_signed(d), SeekFrom::Current(d) => s.pos.checked_add_signed(d) };
        s.pos = p.ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "seek to a negative position"))?;
        Ok(s.pos)
    }
}

impl Read for File { fn read(&mut self, out: &mut [u8]) -> io::Result<usize> { self.read_bytes(out) } }
impl Read for &File { fn read(&mut self, out: &mut [u8]) -> io::Result<usize> { self.read_bytes(out) } }
impl Write for File {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> { self.write_bytes(data) }
    fn flush(&mut self) -> io::Result<()> { self.commit() }
}
impl Write for &File {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> { self.write_bytes(data) }
    fn flush(&mut self) -> io::Result<()> { self.commit() }
}
impl Seek for File { fn seek(&mut self, to: SeekFrom) -> io::Result<u64> { self.seek_to(to) } }
impl Seek for &File { fn seek(&mut self, to: SeekFrom) -> io::Result<u64> { self.seek_to(to) } }

impl Drop for File {
    fn drop(&mut self) { let _ = self.commit(); }
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("File").field("path", &self.path).field("len", &self.st().data.len()).finish() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> &Path { Path::new(s) }

    #[test]
    fn normalise_paths() {
        assert_eq!(normalise(p("/a/./b/../c"), "/home"), "/a/c");
        assert_eq!(normalise(p("x\\y"), "/home"), "/home/x/y");
        assert_eq!(normalise(p("/.."), "/home"), "/");
        assert_eq!(normalise(p(""), "/home"), "/home");
        assert_eq!(normalise(p("/a/b/"), "/"), "/a/b");
    }

    #[test]
    fn read_to_end_and_seek_read_exact() {
        use std::io::{Read, Seek, SeekFrom};
        let v = Vfs::new();
        let data: Vec<u8> = (0..320u32).map(|i| (i * 7) as u8).collect();
        v.write(p("/tmp/x.idx"), &data).unwrap();
        let mut b = vec![];
        v.open_with(p("/tmp/x.idx"), OpenOptions::new().read(true)).unwrap().read_to_end(&mut b).unwrap();
        assert_eq!(b, data);
        let mut f = v.open_with(p("/tmp/x.idx"), OpenOptions::new().read(true)).unwrap();
        f.seek(SeekFrom::Start(100)).unwrap();
        let mut e = vec![0u8; 50];
        f.read_exact(&mut e).unwrap();
        assert_eq!(&e[..], &data[100..150]);
    }

    #[test]
    fn base_folders() {
        let v = Vfs::new();
        assert!(v.is_dir(p("/")) && v.is_dir(p(TMP)) && v.is_dir(p(HOME)));
        assert_eq!(v.current_dir(), PathBuf::from(HOME));
    }

    #[test]
    fn write_read_and_errors() {
        let v = Vfs::new();
        v.write(p("/tmp/a.txt"), b"hello").unwrap();
        assert_eq!(v.read(p("/tmp/a.txt")).unwrap(), b"hello");
        assert_eq!(v.read_to_string(p("/tmp/a.txt")).unwrap(), "hello");
        assert_eq!(v.read(p("/tmp/none")).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(v.write(p("/nodir/a"), b"x").unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(v.write(p("/tmp"), b"x").unwrap_err().kind(), ErrorKind::IsADirectory);
        assert_eq!(v.read(p("/tmp")).unwrap_err().kind(), ErrorKind::IsADirectory);
        assert_eq!(v.write(p("/tmp/a.txt/b"), b"x").unwrap_err().kind(), ErrorKind::NotADirectory);
        v.write(p("/tmp/bad"), &[0xff, 0xfe]).unwrap();
        assert_eq!(v.read_to_string(p("/tmp/bad")).unwrap_err().kind(), ErrorKind::InvalidData);
        // relative to the working folder
        v.write(p("rel.txt"), b"r").unwrap();
        assert!(v.is_file(p("/home/rel.txt")));
    }

    #[test]
    fn dirs_create_and_remove() {
        let v = Vfs::new();
        v.create_dir_all(p("/w/a/b")).unwrap();
        v.create_dir_all(p("/w/a/b")).unwrap();
        assert!(v.is_dir(p("/w/a")));
        assert_eq!(v.create_dir(p("/w/a")).unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(v.create_dir(p("/q/r")).unwrap_err().kind(), ErrorKind::NotFound);
        v.write(p("/w/a/b/f"), b"1").unwrap();
        assert_eq!(v.create_dir_all(p("/w/a/b/f/g")).unwrap_err().kind(), ErrorKind::NotADirectory);
        assert_eq!(v.remove_dir(p("/w/a")).unwrap_err().kind(), ErrorKind::DirectoryNotEmpty);
        assert_eq!(v.remove_file(p("/w/a")).unwrap_err().kind(), ErrorKind::IsADirectory);
        assert_eq!(v.remove_dir_all(p("/w/a/b/f")).unwrap_err().kind(), ErrorKind::NotADirectory);
        v.remove_file(p("/w/a/b/f")).unwrap();
        v.remove_dir(p("/w/a/b")).unwrap();
        v.write(p("/w/a/x"), b"1").unwrap();
        v.write(p("/w-sibling"), b"keep").unwrap();
        v.remove_dir_all(p("/w")).unwrap();
        assert!(!v.exists(p("/w")) && !v.exists(p("/w/a/x")));
        assert!(v.is_file(p("/w-sibling")), "a sibling sharing the prefix is not removed");
        assert_eq!(v.remove_dir_all(p("/")).unwrap_err().kind(), ErrorKind::PermissionDenied);
    }

    #[test]
    fn read_dir_sorted_direct_children() {
        let v = Vfs::new();
        v.create_dir_all(p("/d/b")).unwrap();
        for f in ["/d/c.txt", "/d/a", "/d/b-c", "/d/b/x", "/d/B"] { v.write(p(f), b"").unwrap(); }
        let names: Vec<String> = v.read_dir(p("/d")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["B", "a", "b", "b-c", "c.txt"]);
        let e = v.read_dir(p("/d")).unwrap().map(|e| e.unwrap()).find(|e| e.file_name() == "b").unwrap();
        assert!(e.file_type().unwrap().is_dir() && e.metadata().unwrap().is_dir());
        assert_eq!(e.path(), PathBuf::from("/d/b"));
        assert_eq!(v.read_dir(p("/d/a")).unwrap_err().kind(), ErrorKind::NotADirectory);
        assert_eq!(v.read_dir(p("/zz")).unwrap_err().kind(), ErrorKind::NotFound);
        let root: Vec<String> = v.read_dir(p("/")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(root, ["d", "home", "tmp"]);
    }

    #[test]
    fn rename_and_copy() {
        let v = Vfs::new();
        v.create_dir_all(p("/p/src/sub")).unwrap();
        v.write(p("/p/src/sub/f"), b"data").unwrap();
        v.write(p("/p/one"), b"1").unwrap();
        v.write(p("/p/two"), b"2").unwrap();
        v.rename(p("/p/one"), p("/p/two")).unwrap();
        assert_eq!(v.read(p("/p/two")).unwrap(), b"1");
        assert!(!v.exists(p("/p/one")));
        v.rename(p("/p/src"), p("/p/dst")).unwrap();
        assert_eq!(v.read(p("/p/dst/sub/f")).unwrap(), b"data");
        assert!(!v.exists(p("/p/src")) && !v.exists(p("/p/src/sub/f")));
        assert_eq!(v.rename(p("/p/dst"), p("/p/dst/in")).unwrap_err().kind(), ErrorKind::InvalidInput);
        assert_eq!(v.rename(p("/p/two"), p("/p/dst")).unwrap_err().kind(), ErrorKind::IsADirectory);
        assert_eq!(v.rename(p("/p/none"), p("/p/x")).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(v.copy(p("/p/two"), p("/p/three")).unwrap(), 1);
        assert_eq!(v.read(p("/p/three")).unwrap(), b"1");
        assert_eq!(v.copy(p("/p/dst"), p("/p/four")).unwrap_err().kind(), ErrorKind::IsADirectory);
    }

    #[test]
    fn metadata_and_times() {
        let v = Vfs::new();
        v.write(p("/tmp/a"), b"abc").unwrap();
        let m1 = v.metadata(p("/tmp/a")).unwrap();
        assert!(m1.is_file() && !m1.is_dir() && m1.len() == 3 && !m1.file_type().is_symlink());
        v.write(p("/tmp/a"), b"abcd").unwrap();
        let m2 = v.metadata(p("/tmp/a")).unwrap();
        assert!(m2.modified().unwrap() > m1.modified().unwrap(), "a later write is newer");
        assert_eq!(v.canonicalize(p("/tmp/../tmp/a")).unwrap(), PathBuf::from("/tmp/a"));
        assert!(v.canonicalize(p("/tmp/none")).is_err());
        v.set_clock(|| 1_700_000_000_000);
        v.write(p("/tmp/b"), b"").unwrap();
        assert_eq!(v.metadata(p("/tmp/b")).unwrap().modified().unwrap(), UNIX_EPOCH + Duration::from_millis(1_700_000_000_000));
    }

    #[test]
    fn file_streaming_commits() {
        let v = Vfs::new();
        let w = OpenOptions::new().write(true).create(true).truncate(true).clone();
        {
            let mut f = v.open_with(p("/tmp/s.bin"), &w).unwrap();
            assert!(v.is_file(p("/tmp/s.bin")), "created at open, like std");
            f.write_all(b"hello world").unwrap();
            f.seek(SeekFrom::Start(6)).unwrap();
            f.write_all(b"WORLD!").unwrap();
            assert_eq!(v.read(p("/tmp/s.bin")).unwrap(), b"", "not committed before flush or drop");
            f.flush().unwrap();
            assert_eq!(v.read(p("/tmp/s.bin")).unwrap(), b"hello WORLD!");
            f.set_len(5).unwrap();
            f.seek(SeekFrom::End(2)).unwrap();
            f.write_all(b"x").unwrap();
        }
        assert_eq!(v.read(p("/tmp/s.bin")).unwrap(), b"hello\0\0x", "committed on drop, gap filled with zeros");
        let mut r = v.open_with(p("/tmp/s.bin"), OpenOptions::new().read(true)).unwrap();
        let mut s = Vec::new();
        r.seek(SeekFrom::Start(1)).unwrap();
        r.read_to_end(&mut s).unwrap();
        assert_eq!(s, b"ello\0\0x");
        assert_eq!(r.metadata().unwrap().len(), 8);
        assert!(r.write(b"no").is_err());
        assert!(r.seek(SeekFrom::Current(-100)).is_err());
        let a = OpenOptions::new().append(true).create(true).clone();
        for line in ["1\n", "2\n"] { let mut f = v.open_with(p("/tmp/log"), &a).unwrap(); f.seek(SeekFrom::Start(0)).unwrap(); f.write_all(line.as_bytes()).unwrap(); }
        assert_eq!(v.read_to_string(p("/tmp/log")).unwrap(), "1\n2\n");
        assert_eq!(v.open_with(p("/tmp/none"), OpenOptions::new().read(true)).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(v.open_with(p("/tmp/log"), OpenOptions::new().write(true).create_new(true)).unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(v.open_with(p("/none/x"), &w).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(v.open_with(p("/tmp"), OpenOptions::new().read(true)).unwrap_err().kind(), ErrorKind::IsADirectory);
    }

    #[test]
    fn preload_snapshot_restore() {
        let v = Vfs::new();
        v.preload([("/opt/samples/mini/cpu.sv", &b"module cpu; endmodule"[..]), ("/opt/boards/a7.xdc", &b"#"[..])]).unwrap();
        v.create_dir_all(p("/home/empty")).unwrap();
        assert!(v.is_dir(p("/opt/samples/mini")));
        let snap = v.snapshot();
        assert!(snap.iter().any(|(k, b)| k == "/opt/samples/mini/cpu.sv" && b == b"module cpu; endmodule"));
        assert!(snap.iter().any(|(k, b)| k == "/home/empty/" && b.is_empty()));
        assert!(snap.windows(2).all(|w| w[0].0 < w[1].0), "sorted");
        let u = Vfs::new();
        u.write(p("/tmp/stale"), b"x").unwrap();
        u.restore(snap.clone()).unwrap();
        assert!(!u.exists(p("/tmp/stale")), "restore replaces everything");
        assert_eq!(u.read(p("/opt/boards/a7.xdc")).unwrap(), b"#");
        assert!(u.is_dir(p("/home/empty")));
        assert_eq!(u.snapshot(), snap);
        u.restore(Vec::new()).unwrap();
        assert!(u.is_dir(p(TMP)) && u.is_dir(p(HOME)));
    }

    #[test]
    fn clones_share_files() {
        let v = Vfs::new();
        let w = v.clone();
        v.write(p("/tmp/a"), b"1").unwrap();
        assert!(w.is_file(p("/tmp/a")));
        w.set_current_dir(p("/tmp")).unwrap();
        assert_eq!(v.read(p("a")).unwrap(), b"1");
        assert!(v.set_current_dir(p("/tmp/a")).is_err());
    }

    /// SIMILERA Web persistence: every change moves the generation, reads do not; snapshot_under lists one subtree only.
    #[test]
    fn generation_and_subtree_snapshot() {
        let v = Vfs::new();
        v.write(p("/tmp/t"), b"x").unwrap();
        let g0 = v.generation();
        let _ = v.read(p("/tmp/t")); let _ = v.exists(p("/home")); let _ = v.snapshot();
        assert_eq!(v.generation(), g0, "reads do not count");
        v.create_dir_all(p("/home/a/b")).unwrap(); let g1 = v.generation(); assert!(g1 > g0);
        v.write(p("/home/a/b/f.v"), b"m").unwrap(); let g2 = v.generation(); assert!(g2 > g1);
        v.rename(p("/home/a/b/f.v"), p("/home/a/g.v")).unwrap(); let g3 = v.generation(); assert!(g3 > g2);
        v.remove_file(p("/home/a/g.v")).unwrap(); let g4 = v.generation(); assert!(g4 > g3);
        v.write(p("/home/a/h.v"), b"h").unwrap(); v.write(p("/homework"), b"no").unwrap();
        let s = v.snapshot_under("/home");
        let names: Vec<&str> = s.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, vec!["/home/", "/home/a/", "/home/a/b/", "/home/a/h.v"]);
        v.remove_dir_all(p("/home/a")).unwrap(); assert!(v.generation() > g4);
    }
}

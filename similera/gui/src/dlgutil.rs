// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// Helpers for dialogs (error log S13/B1, S20, S28): the part of the window that is not covered by the taskbar (dialogs are kept inside it), the
// main window as the owner of the native file dialogs (Windows centres an owned dialog on its owner and keeps it on the owner's monitor), and
// typed paths with forward slashes.
use eframe::egui::{self, pos2, Rect};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};

/// The native handle of the main window, set every frame by the shell; 0 before the first frame (and on other systems).
static OWNER: AtomicIsize = AtomicIsize::new(0);

pub fn set_owner(hwnd: isize) { OWNER.store(hwnd, Ordering::Relaxed); }

/// The main window as a parent for rfd (Windows only; elsewhere the dialog has no parent, as before).
struct Owner(isize);
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let h = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        // SAFETY: the handle is the main window's, which lives as long as the program; rfd only uses it during the (modal) call
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(h))) })
    }
}
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: the Windows display handle carries no data
        Ok(unsafe { raw_window_handle::DisplayHandle::borrow_raw(raw_window_handle::RawDisplayHandle::Windows(raw_window_handle::WindowsDisplayHandle::new())) })
    }
}

/// A native file dialog owned by the main window (S20, S28): it opens on the main window's monitor, centred on it, and stays above it.
pub fn file_dialog() -> FileDialog {
    let d = FileDialog::new();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let h = OWNER.load(Ordering::Relaxed);
        if cfg!(windows) && h != 0 { return FileDialog(d.0.set_parent(&Owner(h))); }
    }
    d
}

// ---- file dialogs on the desktop and in the browser (SIMILERA Web, report 78) ----
// Every file dialog of the GUI is made here. On the desktop `FileDialog` is rfd's blocking dialog, unchanged. In a browser a dialog cannot block:
// `pick_file`/`pick_files` open the browser's file picker and return `None` at once; the chosen files arrive later through `take_picked`, which the
// shell reads every frame. `save_download` gives a path under `DOWNLOADS`; `write_file` to such a path is a browser download. Folder pickers and
// `save_file` are not available in a browser yet: they return `None` and leave a notice (`take_notices`) for the shell to show. Nothing panics.

/// Files chosen in the browser's file picker: the dialog's title (what it was for) and each file's name and bytes.
#[derive(Clone, Debug, Default)]
pub struct Picked { pub title: String, pub files: Vec<(String, Vec<u8>)> }

static PICKED: std::sync::Mutex<Vec<Picked>> = std::sync::Mutex::new(Vec::new());
static NOTICES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static REPAINT: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

/// The folder of paths that `write_file` turns into browser downloads (never a real folder).
pub const DOWNLOADS: &str = "/downloads";

/// Called once a frame by the shell: keeps the context so that a file arriving from the browser's picker asks for a frame.
pub fn set_repaint_ctx(ctx: &egui::Context) { if let Ok(mut g) = REPAINT.lock() { if g.is_none() { *g = Some(ctx.clone()); } } }
#[allow(dead_code)]
fn repaint() { if let Ok(g) = REPAINT.lock() { if let Some(c) = g.as_ref() { c.request_repaint(); } } }
/// Files chosen in the browser since the last call (always empty on the desktop).
pub fn take_picked() -> Vec<Picked> { PICKED.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default() }
/// Notices of dialogs that are not available here (always empty on the desktop).
pub fn take_notices() -> Vec<String> { NOTICES.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default() }
fn notice(s: impl Into<String>) { if let Ok(mut v) = NOTICES.lock() { v.push(s.into()); } repaint(); }

/// Writes a file chosen with `save_file`/`save_download`: on the desktop `similera_core::fsx::write`; in a browser a path under `DOWNLOADS` is downloaded.
pub fn write_file(path: &std::path::Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Ok(rest) = path.strip_prefix(DOWNLOADS) {
            let name = rest.to_string_lossy().to_string();
            return download(if name.is_empty() { "download" } else { &name }, bytes.as_ref()).map(|_| ()).map_err(std::io::Error::other);
        }
    }
    similera_core::fsx::write(path, bytes)
}

/// After a file was written to a path from `save_download` (e.g. by the archive writer): in a browser the file is taken out of the virtual file
/// system and downloaded (returns true); on the desktop, or for any other path, nothing happens (false).
pub fn finish_download(path: &std::path::Path) -> Result<bool, String> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Ok(rest) = path.strip_prefix(DOWNLOADS) {
            let bytes = similera_core::fsx::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let _ = similera_core::fsx::remove_file(path);
            let name = rest.to_string_lossy().to_string();
            download(if name.is_empty() { "download" } else { &name }, &bytes)?;
            return Ok(true);
        }
    }
    let _ = path;
    Ok(false)
}

/// A notice for the shell to show (a toast), e.g. from the browser storage layer of the web crate.
pub fn web_notice(s: impl Into<String>) { notice(s) }

/// Set when the user saves files (Save, Save All): the web crate then writes browser storage at once and asks the browser to keep it.
static SAVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn mark_saved() { SAVED.store(true, Ordering::Relaxed); }
/// True once after each `mark_saved`.
pub fn take_saved() -> bool { SAVED.swap(false, Ordering::Relaxed) }

/// Desktop: rfd's blocking file dialog (the same calls as before).
#[cfg(not(target_arch = "wasm32"))]
pub struct FileDialog(rfd::FileDialog);
#[cfg(not(target_arch = "wasm32"))]
impl FileDialog {
    pub fn new() -> Self { FileDialog(rfd::FileDialog::new()) }
    pub fn set_title(self, t: impl Into<String>) -> Self { FileDialog(self.0.set_title(t)) }
    pub fn set_file_name(self, n: impl Into<String>) -> Self { FileDialog(self.0.set_file_name(n)) }
    pub fn set_directory<P: AsRef<std::path::Path>>(self, p: P) -> Self { FileDialog(self.0.set_directory(p)) }
    pub fn add_filter(self, name: impl Into<String>, ext: &[impl ToString]) -> Self { FileDialog(self.0.add_filter(name, ext)) }
    pub fn pick_file(self) -> Option<PathBuf> { self.0.pick_file() }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> { self.0.pick_files() }
    pub fn pick_folder(self) -> Option<PathBuf> { self.0.pick_folder() }
    pub fn save_file(self) -> Option<PathBuf> { self.0.save_file() }
    /// The same as `save_file` on the desktop; in a browser the file is downloaded (write it with `write_file`).
    pub fn save_download(self) -> Option<PathBuf> { self.0.save_file() }
}

/// Browser: the picker is asynchronous (see above).
#[cfg(target_arch = "wasm32")]
pub struct FileDialog { title: String, file_name: String, filters: Vec<(String, Vec<String>)> }
#[cfg(target_arch = "wasm32")]
impl FileDialog {
    pub fn new() -> Self { FileDialog { title: String::new(), file_name: String::new(), filters: vec![] } }
    pub fn set_title(mut self, t: impl Into<String>) -> Self { self.title = t.into(); self }
    pub fn set_file_name(mut self, n: impl Into<String>) -> Self { self.file_name = n.into(); self }
    pub fn set_directory<P: AsRef<std::path::Path>>(self, _p: P) -> Self { self }
    pub fn add_filter(mut self, name: impl Into<String>, ext: &[impl ToString]) -> Self { self.filters.push((name.into(), ext.iter().map(|e| e.to_string()).collect())); self }
    fn what(&self) -> String { if self.title.is_empty() { "this file dialog".into() } else { format!("\"{}\"", self.title) } }
    fn spawn_pick(self, multi: bool) {
        let mut d = rfd::AsyncFileDialog::new();
        if !self.title.is_empty() { d = d.set_title(&self.title); }
        for (n, e) in &self.filters { d = d.add_filter(n, e); }
        let title = self.title;
        wasm_bindgen_futures::spawn_local(async move {
            let handles = if multi { d.pick_files().await.unwrap_or_default() } else { d.pick_file().await.into_iter().collect() };
            let mut files = vec![];
            for h in handles { let name = h.file_name(); files.push((name, h.read().await)); }
            if !files.is_empty() { if let Ok(mut v) = PICKED.lock() { v.push(Picked { title, files }); } repaint(); }
        });
    }
    pub fn pick_file(self) -> Option<PathBuf> { self.spawn_pick(false); None }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> { self.spawn_pick(true); None }
    pub fn pick_folder(self) -> Option<PathBuf> { notice(format!("Choosing a folder ({}) is not available in the browser yet", self.what())); None }
    pub fn save_file(self) -> Option<PathBuf> { notice(format!("Saving to a chosen file ({}) is not available in the browser yet", self.what())); None }
    pub fn save_download(self) -> Option<PathBuf> {
        let n = if self.file_name.is_empty() { "download".to_string() } else { self.file_name.replace(['/', '\\'], "_") };
        Some(PathBuf::from(DOWNLOADS).join(n))
    }
}

/// Files dropped on the page: read in the background, then handed out by `take_picked` under `title`.
#[cfg(target_arch = "wasm32")]
pub fn read_dropped(title: &'static str, files: Vec<egui::DroppedFileHandle>) {
    wasm_bindgen_futures::spawn_local(async move {
        let mut out = vec![];
        for f in &files {
            let name = f.path().to_string_lossy().to_string();
            match f.bytes_async().await { Ok(b) => out.push((name, b)), Err(e) => notice(format!("Cannot read {name}: {e}")) }
        }
        if !out.is_empty() { if let Ok(mut v) = PICKED.lock() { v.push(Picked { title: title.into(), files: out }); } repaint(); }
    });
}

/// A browser download of `bytes` as the file `name` (an object URL clicked through a hidden link).
#[cfg(target_arch = "wasm32")]
pub fn download(name: &str, bytes: &[u8]) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    let e = |x: wasm_bindgen::JsValue| format!("{x:?}");
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).map_err(e)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(e)?;
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let a: web_sys::HtmlAnchorElement = doc.create_element("a").map_err(e)?.dyn_into().map_err(|_| "not an anchor".to_string())?;
    a.set_href(&url);
    a.set_download(name);
    a.click();
    Ok(name.to_string())
}

/// A short sentence with a small "?" behind it; `more` is the rest of the explanation, shown on hover and, after a click, in a box that stays.
pub fn brief(ui: &mut egui::Ui, p: &crate::theme::Palette, short: &str, more: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new(short).color(p.dim));
        let (r, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Explain: {short}")));   // not a11y::name: schem_view uses this file too
        let hot = resp.hovered() || resp.has_focus();
        ui.painter().circle_stroke(r.center(), 7.5, egui::Stroke::new(1.0, if hot { p.accent } else { p.dim }));
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(11.5), if hot { p.accent } else { p.dim });
        let text = |ui: &mut egui::Ui| { ui.set_max_width(340.0); ui.add(egui::Label::new(more).wrap()); };
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let open = egui::Popup::from_toggle_button_response(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(text).is_some();
        if !open { resp.on_hover_ui(text); }
    });
}

/// The less used part of a dialog, folded under `label`; `open`: unfolded from the start, because something in it is set.
pub fn more(ui: &mut egui::Ui, label: &str, open: bool, add: impl FnOnce(&mut egui::Ui)) { egui::CollapsingHeader::new(label).id_salt(("dlg_more", label)).default_open(open).show(ui, add); }

/// A path typed by the user: surrounding spaces and quotes removed, and on Windows `/` turned into `\` (the native dialog refuses `F:/x.v`).
pub fn typed_path(s: &str) -> PathBuf {
    let t = s.trim();
    let t = t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(t).trim();
    if cfg!(windows) { PathBuf::from(t.replace('/', "\\")) } else { PathBuf::from(t) }
}

const WORK_ID: &str = "similera_work_area";

/// Stores the part of the window's client area that lies inside the monitor's work area (not under the taskbar), in points. Called once a
/// frame by the shell; `None` when it cannot be read.
pub fn update_work_area(ctx: &egui::Context, hwnd: isize) {
    let r = work_area_points(hwnd, ctx.pixels_per_point());
    ctx.data_mut(|d| { match r { Some(r) => { d.insert_temp(egui::Id::new(WORK_ID), r); } None => { d.remove::<Rect>(egui::Id::new(WORK_ID)); } } });
}

/// A dialog's contents at their own height, with a scroll bar only when the program's window is too low for them. (`Window::vscroll` keeps the
/// height a dialog once had, so a shortened one ends in empty space.)
pub fn fit<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let h = (ui.ctx().content_rect().height() - 90.0).max(90.0);
    egui::ScrollArea::vertical().max_height(h).show(ui, add).inner
}

/// Where a dialog may be: the window's content area without the part under the taskbar, less a small margin.
pub fn dialog_area(ctx: &egui::Context) -> Rect {
    let c = ctx.content_rect();
    let w = ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(WORK_ID)));
    clip_area(c, w).shrink(8.0)
}

/// `content` limited to `work` when the two overlap enough to hold a dialog (else `content`).
pub fn clip_area(content: Rect, work: Option<Rect>) -> Rect {
    match work.map(|w| content.intersect(w)) { Some(r) if r.width() >= 240.0 && r.height() >= 180.0 => r, _ => content }
}

/// The client area of `hwnd` that is inside its monitor's work area, in points relative to the client area's top left.
pub fn work_area_points(hwnd: isize, ppp: f32) -> Option<Rect> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[repr(C)] #[derive(Default)] struct R { l: i32, t: i32, r: i32, b: i32 }
        #[repr(C)] #[derive(Default)] struct P { x: i32, y: i32 }
        #[repr(C)] #[derive(Default)] struct Mi { size: u32, monitor: R, work: R, flags: u32 }
        extern "system" {
            fn MonitorFromWindow(h: *mut c_void, flags: u32) -> *mut c_void;
            fn GetMonitorInfoW(m: *mut c_void, mi: *mut Mi) -> i32;
            fn ClientToScreen(h: *mut c_void, p: *mut P) -> i32;
            fn GetClientRect(h: *mut c_void, r: *mut R) -> i32;
        }
        if hwnd == 0 || !(ppp > 0.0) { return None; }
        let h = hwnd as *mut c_void;
        let mut mi = Mi { size: std::mem::size_of::<Mi>() as u32, ..Default::default() };
        let (mut o, mut cr) = (P::default(), R::default());
        // SAFETY: plain Win32 queries on our own window handle with properly sized out-structures
        let ok = unsafe { let m = MonitorFromWindow(h, 2); !m.is_null() && GetMonitorInfoW(m, &mut mi) != 0 && ClientToScreen(h, &mut o) != 0 && GetClientRect(h, &mut cr) != 0 };
        if !ok { return None; }
        return client_work_rect((o.x, o.y), (cr.r - cr.l, cr.b - cr.t), (mi.work.l, mi.work.t, mi.work.r, mi.work.b), ppp);
    }
    #[allow(unreachable_code)]
    { let _ = (hwnd, ppp); None }
}

/// The start size suits a screen at 100 %; at 150 % on a 1920 x 1080 screen it is larger than the screen (2026-12-26). A window (`l, t, r, b`, physical
/// pixels) that is not inside the work area gets at most 94 % of its width and height, centred; `None` when it fits as it is.
pub fn fitted_rect(win: (i32, i32, i32, i32), work: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let (ww, wh) = (work.2 - work.0, work.3 - work.1);
    if ww <= 0 || wh <= 0 || (win.0 >= work.0 && win.1 >= work.1 && win.2 <= work.2 && win.3 <= work.3) { return None; }
    let (w, h) = ((win.2 - win.0).min(ww * 94 / 100), (win.3 - win.1).min(wh * 94 / 100));
    let (l, t) = (work.0 + (ww - w) / 2, work.1 + (wh - h) / 2);
    Some((l, t, l + w, t + h))
}

/// Moves and shrinks our window into the work area of its screen when it does not fit there (called once, before it is shown).
pub fn fit_to_screen(hwnd: isize) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[repr(C)] #[derive(Default)] struct R { l: i32, t: i32, r: i32, b: i32 }
        #[repr(C)] #[derive(Default)] struct Mi { size: u32, monitor: R, work: R, flags: u32 }
        extern "system" {
            fn MonitorFromWindow(h: *mut c_void, flags: u32) -> *mut c_void;
            fn GetMonitorInfoW(m: *mut c_void, mi: *mut Mi) -> i32;
            fn GetWindowRect(h: *mut c_void, r: *mut R) -> i32;
            fn SetWindowPos(h: *mut c_void, after: *mut c_void, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        }
        if hwnd == 0 { return; }
        let h = hwnd as *mut c_void;
        let (mut mi, mut w) = (Mi { size: std::mem::size_of::<Mi>() as u32, ..Default::default() }, R::default());
        // SAFETY: plain Win32 calls on our own window handle with properly sized out-structures
        let ok = unsafe { let m = MonitorFromWindow(h, 2); !m.is_null() && GetMonitorInfoW(m, &mut mi) != 0 && GetWindowRect(h, &mut w) != 0 };
        if !ok { return; }
        // SWP_NOZORDER | SWP_NOACTIVATE
        if let Some((l, t, r, b)) = fitted_rect((w.l, w.t, w.r, w.b), (mi.work.l, mi.work.t, mi.work.r, mi.work.b)) { unsafe { SetWindowPos(h, std::ptr::null_mut(), l, t, r - l, b - t, 0x0004 | 0x0010); } }
    }
    let _ = hwnd;
}

/// Whether our window is the active one (true where this cannot be read).
pub fn is_foreground(hwnd: isize) -> bool {
    #[cfg(windows)]
    {
        extern "system" { fn GetForegroundWindow() -> *mut std::ffi::c_void; }
        if hwnd != 0 { return unsafe { GetForegroundWindow() } as isize == hwnd; }
    }
    let _ = hwnd; true
}

/// Pure part of `work_area_points`: client origin and size and the work area in physical pixels to a rectangle in points.
pub fn client_work_rect(origin: (i32, i32), size: (i32, i32), work: (i32, i32, i32, i32), ppp: f32) -> Option<Rect> {
    let (l, t) = ((work.0 - origin.0).max(0), (work.1 - origin.1).max(0));
    let (r, b) = ((work.2 - origin.0).min(size.0), (work.3 - origin.1).min(size.1));
    if r <= l || b <= t || !(ppp > 0.0) { return None; }
    Some(Rect::from_min_max(pos2(l as f32 / ppp, t as f32 / ppp), pos2(r as f32 / ppp, b as f32 / ppp)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn typed_paths_take_forward_slashes_and_quotes() {
        let p = typed_path("  \"F:/work/exp03/top.v\" ");
        if cfg!(windows) { assert_eq!(p, PathBuf::from("F:\\work\\exp03\\top.v")); } else { assert_eq!(p, PathBuf::from("F:/work/exp03/top.v")); }
        assert_eq!(typed_path("C:\\a\\b.sv"), PathBuf::from("C:\\a\\b.sv"));
        assert_eq!(typed_path("   "), PathBuf::from(""));
    }

    /// 1.0.2: at 150 % on a 1920 x 1080 screen the start window was larger than the screen.
    #[test]
    fn a_start_window_larger_than_the_screen_is_fitted() {
        // 1280 x 740 points at 150 % on a 1920 x 1080 screen with the taskbar
        let work = (0, 0, 1920, 1008);
        let (l, t, r, b) = fitted_rect((36, 18, 1956, 1128), work).unwrap();
        assert!(l > 0 && t > 0 && r < 1920 && b < 1008 && r - l == 1804 && b - t == 947);
        // at 100 % it fits and stays where it is
        assert_eq!(fitted_rect((24, 12, 1304, 752), work), None);
        // a small window off the edge keeps its size; a second screen keeps its own origin
        let (l, t, r, b) = fitted_rect((4000, 100, 4800, 700), (2304, 0, 4608, 1224)).unwrap();
        assert!((r - l, b - t) == (800, 600) && l >= 2304 && r <= 4608 && t >= 0);
        assert_eq!(fitted_rect((0, 0, 10, 10), (0, 0, 0, 0)), None);
    }

    /// S13: a maximised borderless window on a 2304x1296 monitor with a 72-px taskbar: the 1224-px work area is what a dialog may use.
    #[test]
    fn work_area_excludes_the_taskbar() {
        let r = client_work_rect((0, 0), (2304, 1296), (0, 0, 2304, 1224), 1.0).unwrap();
        assert_eq!((r.width(), r.height()), (2304.0, 1224.0));
        // 150 % scale: points, not pixels
        let r = client_work_rect((0, 0), (2304, 1296), (0, 0, 2304, 1224), 1.5).unwrap();
        assert!((r.height() - 816.0).abs() < 0.01);
        // a window on the second monitor that is not covered: the whole client area
        let r = client_work_rect((2400, 100), (800, 600), (2304, 0, 4608, 1224), 1.0).unwrap();
        assert_eq!(r, Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)));
        // no overlap at all: none
        assert!(client_work_rect((0, 0), (100, 100), (500, 500, 900, 900), 1.0).is_none());
        // clip_area keeps the content when the work rectangle is too small to hold a dialog
        let c = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        assert_eq!(clip_area(c, Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0)))), c);
        assert_eq!(clip_area(c, Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0)))).height(), 700.0);
        assert_eq!(clip_area(c, None), c);
    }
}

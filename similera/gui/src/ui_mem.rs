// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// N-09 (report 64, row W6): the Memory tab. The words of the design's memories as Run Simulation wrote them to the waveform file
// (similera_core::memview: a second top-level module names every word), shown at the time of cursor A of the Simulation view: one row per 8 or
// 16 addresses, the words written at that very time highlighted, never-written (x) words dim. "Previous write" and "Next write" move cursor A
// to the time a word of this memory changed. A click on a word shows its address, its value in every radix and how often it was written.
use crate::theme::Palette;
use eframe::egui::{self, vec2, Color32, CornerRadius, RichText, Sense, Ui};
use similera_core::memview::{self, InVcd};
use similera_core::value4::V4;
use similera_core::vcd::Vcd;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Radix { #[default] Hex, Dec, Bin, Ascii }

#[derive(Default)]
pub struct State {
    pub sel: usize,
    pub radix: Radix,
    pub word: Option<i64>,
    /// the memories found in the waveform file last read (and which file it was, by pointer)
    mems: Vec<InVcd>,
    seen: Option<usize>,
    /// for the scripted checks: the time shown, the words highlighted, and the centre of each word cell drawn last frame (address -> point)
    pub t_ns: f64,
    pub hot: Vec<i64>,
    pub probe: Vec<(i64, egui::Pos2)>,
}

/// What the tab asks the shell to do: move cursor A of the Simulation view.
#[derive(Default)]
pub struct Out { pub set_cursor: Option<f64> }

/// A word as text in a radix (`width` bits); any unknown bit shows as x.
pub fn word_text(v: V4, width: u32, r: Radix) -> String {
    let w = width.clamp(1, 64) as usize;
    if !v.is_known() {
        return match r { Radix::Hex => "x".repeat((w + 3) / 4), Radix::Bin => "x".repeat(w), Radix::Dec => "x".into(), Radix::Ascii => "?".into() };
    }
    let n = v.v;
    match r {
        Radix::Hex => format!("{:0d$X}", n, d = (w + 3) / 4),
        Radix::Dec => n.to_string(),
        Radix::Bin => format!("{:0d$b}", n, d = w),
        Radix::Ascii => { let c = (n & 0xFF) as u8; if (0x20..0x7F).contains(&c) { (c as char).to_string() } else { ".".into() } }
    }
}

impl State {
    /// The memories of the waveform file (read again when another file is loaded).
    fn refresh(&mut self, vcd: &Arc<Vcd>) {
        let key = Arc::as_ptr(vcd) as usize;
        if self.seen == Some(key) { return; }
        let keep = self.mems.get(self.sel).map(|m| (m.scope.clone(), m.name.clone()));
        self.mems = memview::in_vcd(vcd);
        self.sel = keep.and_then(|k| self.mems.iter().position(|m| (m.scope.clone(), m.name.clone()) == k)).unwrap_or(0);
        self.seen = Some(key);
    }

    /// For the scripted checks: `mem[n=memories sel=scope.name words=n t=ns hot=a,b radix=r word=a probe=addr@x:y,...]`.
    pub fn debug(&self) -> String {
        match self.mems.get(self.sel) {
            None => format!("mem[n={}]", self.mems.len()),
            Some(m) => format!("mem[n={} sel={}.{} words={} t={} hot={} radix={:?} word={} probe={}]", self.mems.len(), m.scope, m.name, m.words.len(), self.t_ns,
                if self.hot.is_empty() { "-".to_string() } else { self.hot.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(",") }, self.radix,
                self.word.map_or("-".to_string(), |w| w.to_string()), self.probe.iter().take(4).map(|(a, p)| format!("{a}@{:.0}:{:.0}", p.x, p.y)).collect::<Vec<_>>().join(",")),
        }
    }

    /// `vcd`: the waveform file of the Simulation view; `cursor_ns`: its cursor A.
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette, vcd: Option<&Arc<Vcd>>, cursor_ns: Option<f32>) -> Out {
        let mut out = Out::default();
        self.probe.clear();
        let Some(vcd) = vcd else {
            ui.add_space(16.0);
            ui.label(RichText::new("Run Simulation (F5): the memories of the design appear here, at the time of cursor A of the Simulation view.").color(p.dim));
            return out;
        };
        self.refresh(vcd);
        if self.mems.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("The waveform file holds no memory words.").color(p.text));
            ui.label(RichText::new("Run Simulation names every word of the design's memories (unpacked arrays such as logic [7:0] mem [16]) when it finds them in the design files. The run's log (Consoles) says why when it did not (for example a testbench that opens its dump after a delay).").color(p.dim));
            return out;
        }
        self.sel = self.sel.min(self.mems.len() - 1);
        let m = self.mems[self.sel].clone();
        let t = cursor_ns.unwrap_or(0.0) as f64;
        self.t_ns = t;
        let writes = m.write_times(vcd);
        self.hot = m.written_at(vcd, t);
        // toolbar
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("Memory").color(p.dim));
            egui::ComboBox::from_id_salt("mem_pick").selected_text(format!("{}.{}", m.scope, m.name)).show_ui(ui, |ui| {
                for (i, x) in self.mems.iter().enumerate() {
                    if ui.selectable_label(i == self.sel, format!("{}.{}  ({} x {} bits)", x.scope, x.name, x.words.len(), x.width)).clicked() { self.sel = i; self.word = None; }
                }
            });
            ui.separator();
            for (r, n) in [(Radix::Hex, "Hex"), (Radix::Dec, "Dec"), (Radix::Bin, "Bin"), (Radix::Ascii, "ASCII")] {
                let resp = ui.selectable_label(self.radix == r, n);
                crate::a11y::selected(&resp, n, self.radix == r);
                if resp.clicked() { self.radix = r; }
            }
            ui.separator();
            let prev = writes.iter().copied().filter(|&w| w < t - 1e-6).last();
            let next = writes.iter().copied().find(|&w| w > t + 1e-6);
            if ui.add_enabled(prev.is_some(), egui::Button::new("< Previous write")).on_hover_text("move cursor A of the Simulation view to the last earlier time a word of this memory changed").clicked() { out.set_cursor = prev; }
            if ui.add_enabled(next.is_some(), egui::Button::new("Next write >")).on_hover_text("move cursor A of the Simulation view to the next time a word of this memory changes").clicked() { out.set_cursor = next; }
        });
        let fmt_t = |ns: f64| if ns >= 1000.0 { format!("{:.3} us", ns / 1000.0) } else { format!("{ns:.0} ns") };
        ui.label(RichText::new(format!("{} words of {} bits at {} (cursor A of the Simulation view); {} write time(s) in the run; highlighted: written at this time",
            m.words.len(), m.width, fmt_t(t), writes.len())).color(p.dim));
        // the grid
        let per_row = if self.radix == Radix::Bin && m.width > 8 { 4 } else if m.words.len() > 64 && self.radix != Radix::Bin { 16 } else { 8 };
        let cell_chars = match self.radix { Radix::Hex => ((m.width as usize + 3) / 4).max(2), Radix::Dec => (m.width as f64 * 0.302).ceil() as usize + 1, Radix::Bin => m.width as usize, Radix::Ascii => 1 };
        let font = egui::FontId::monospace(13.0);
        let cw = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        let cell = vec2((cell_chars.max(2) as f32) * cw + 14.0, 22.0);
        let addr_w = 9.0 * cw;
        let rows = (m.words.len() + per_row - 1) / per_row;
        egui::ScrollArea::vertical().id_salt("mem_grid").max_height((ui.available_height() - 70.0).max(80.0)).show(ui, |ui| {
            for r in 0..rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let first = m.words[r * per_row].0;
                    let (ar, _) = ui.allocate_exact_size(vec2(addr_w, cell.y), Sense::hover());
                    ui.painter().text(ar.left_center(), egui::Align2::LEFT_CENTER, format!("{first:>4} {:>3X}h", first), font.clone(), p.dim);
                    for k in 0..per_row {
                        let Some(&(a, vi)) = m.words.get(r * per_row + k) else { break };
                        let v = vcd.value_at(vi, t);
                        let txt = word_text(v, m.width, self.radix);
                        let hot = self.hot.contains(&a);
                        let sel = self.word == Some(a);
                        let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                        crate::a11y::name(&resp, &format!("{}[{a}] = {txt}", m.name), true);
                        let bg = if hot { Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 90) } else if resp.hovered() { p.hover } else { p.raised };
                        ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
                        if sel { ui.painter().rect_stroke(rect, CornerRadius::same(3), egui::Stroke::new(1.5, p.accent), egui::StrokeKind::Inside); }
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &txt, font.clone(), if v.is_known() { p.text } else { p.dim });
                        self.probe.push((a, rect.center()));
                        if resp.clicked() { self.word = Some(a); }
                        let n = m.writes(vcd, vi);
                        let _ = resp.on_hover_text(format!("{}[{a}]: hex {}  dec {}  bin {}\nwritten {n} time(s) in the run", m.name, word_text(v, m.width, Radix::Hex), word_text(v, m.width, Radix::Dec), word_text(v, m.width, Radix::Bin)));
                    }
                });
            }
        });
        // the selected word's history
        if let Some(a) = self.word {
            if let Some(&(_, vi)) = m.words.iter().find(|w| w.0 == a) {
                let hist: Vec<String> = vcd.ch[vi].iter().filter(|c| c.0 > 0).take(12).map(|c| format!("{} at {}", word_text(c.1, m.width, self.radix), fmt_t(c.0 as f64 * vcd.ps_per_unit / 1000.0))).collect();
                ui.label(RichText::new(format!("{}[{a}]: {}", m.name, if hist.is_empty() { "never written in the run".to_string() } else { hist.join(", ") })).color(p.text));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_in_each_radix() {
        let v = V4::known(0x41, 8);
        assert_eq!(word_text(v, 8, Radix::Hex), "41");
        assert_eq!(word_text(v, 8, Radix::Dec), "65");
        assert_eq!(word_text(v, 8, Radix::Bin), "01000001");
        assert_eq!(word_text(v, 8, Radix::Ascii), "A");
        assert_eq!(word_text(V4::known(3, 4), 4, Radix::Hex), "3");
        assert_eq!(word_text(V4::all_x(8), 8, Radix::Hex), "xx");
        assert_eq!(word_text(V4::known(0x0A, 8), 8, Radix::Ascii), ".");
    }
}

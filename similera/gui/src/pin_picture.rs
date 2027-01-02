// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Licensed under the Apache License, Version 2.0.
// The board's picture in Pin Assignment (2.0.0 phase 9f): with a port bit selected in the table, a click on an LED, switch, button or pin of the
// picture puts the bit there and selects the next bit without a pin. The drawing is the one of Board Simulation, without lights.
use eframe::egui::{self, pos2, vec2, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use similera_core::board::{BoardPack, PinTable, PortBit};
use similera_core::boardlayout::{Layout, Shape as LShape};
use crate::{theme::Palette, ui_board};

#[derive(Default)]
pub struct Pic { board: String, layout: Option<Layout>, /** the drawn board, kept until its place or size changes */ drawn: Option<((Pos2, f32, f32, bool), Vec<Shape>)>, #[cfg(test)] pub at: Option<(Pos2, f32)> }

fn fits(b: &PortBit, dir: &str) -> bool { b.inout || !((b.input && dir == "out") || (!b.input && dir == "in")) }

/// The resource a click on `s` gives to `bit`: of a part with several (a digit, a three-colour LED) the next one after the bit's own, else the
/// first free one.
pub fn give(s: &LShape, bit: &PortBit, table: &PinTable, board: &BoardPack) -> Option<String> {
    let of: Vec<&String> = s.res.iter().filter(|r| board.by_id(r).is_some_and(|r| fits(bit, &r.dir))).collect();
    let own = table.assign.get(&bit.name).and_then(|a| of.iter().position(|r| *r == a));
    match own {
        Some(i) => of.get((i + 1) % of.len()).map(|r| r.to_string()),
        None => of.iter().find(|r| !table.assign.values().any(|v| v == **r)).or(of.first()).map(|r| r.to_string()),
    }
}

/// What the pointer over `s` shows: each line of the part with its pin and the port bit on it.
fn words(s: &LShape, table: &PinTable, board: &BoardPack) -> String {
    s.res.iter().filter_map(|r| board.by_id(r)).map(|r| {
        let on: Vec<&str> = table.assign.iter().filter(|a| *a.1 == r.id).map(|a| a.0.as_str()).collect();
        format!("{}  pin {}{}", r.label, r.pin, if on.is_empty() { String::new() } else { format!(":  {}", on.join(", ")) })
    }).collect::<Vec<_>>().join("\n")
}

impl Pic {
    /// True when the board has a drawing.
    pub fn load(&mut self, b: &BoardPack) -> bool {
        if self.board != b.id { self.board = b.id.clone(); self.layout = Layout::for_board(b).ok().flatten(); self.drawn = None; }
        self.layout.is_some()
    }

    /// Draws the board in at most `height` points; the clicked part's line for the selected `bit`, or a text when no bit is selected.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, table: &PinTable, board: &BoardPack, bit: Option<&PortBit>, height: f32) -> Option<Result<String, String>> {
        let l = self.layout.as_ref()?;
        let w = ui.available_width();
        // the connectors stand over the edge of the circuit board
        let edge = 36.0;
        let s = (w / (l.size[0] + 2.0 * edge)).min(height / (l.size[1] + 2.0 * edge));
        let (r, resp) = ui.allocate_exact_size(vec2(w, (l.size[1] + 2.0 * edge) * s), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        crate::a11y::name(&resp, "Board picture: click a part to give it to the selected port bit", true);
        let ppp = ui.ctx().pixels_per_point();
        let o = pos2(((r.center().x - l.size[0] * s * 0.5) * ppp).round() / ppp, ((r.top() + edge * s) * ppp).round() / ppp);
        #[cfg(test)] { self.at = Some((o, s)); }
        let painter = ui.painter_at(r);
        let key = (o, s, ppp, p.dark);
        if self.drawn.as_ref().map_or(true, |d| d.0 != key) { 
            let mut v = ui_board::board_shapes(&painter, l, o, s, ppp, p.editor);
            // the switches' levers, the buttons and the dark lights
            v.extend(ui_board::board_lights(&painter, &mut ui_board::State::default(), l, None, o, s, ppp, p));
            self.drawn = Some((key, v));
        }
        painter.extend(self.drawn.as_ref().map(|d| d.1.clone()).unwrap_or_default());
        let parts = || l.shapes.iter().filter(|x| x.res.iter().any(|r| board.by_id(r).is_some())).filter_map(|x| ui_board::hit_box(x).map(|b| (x, Rect::from_min_size(o + vec2(b.0, b.1) * s, vec2(b.2, b.3) * s))));
        let own = bit.and_then(|b| table.assign.get(&b.name));
        for (x, at) in parts() {
            if own.is_some_and(|a| x.res.contains(a)) { painter.rect_stroke(at.expand(3.0), CornerRadius::same(3), Stroke::new(3.0, p.accent), StrokeKind::Middle); }
            else if x.res.iter().any(|r| table.assign.values().any(|v| v == r)) { painter.rect_stroke(at.expand(1.5), CornerRadius::same(3), Stroke::new(1.5, p.ok), StrokeKind::Middle); }
        }
        // the smallest part under the pointer, with a margin for the small ones
        let q = resp.hover_pos()?;
        let (hit, at) = parts().filter(|x| x.1.expand(2.0).contains(q)).min_by(|a, b| a.1.area().total_cmp(&b.1.area()))?;
        painter.rect_stroke(at.expand(3.0), CornerRadius::same(3), Stroke::new(1.5, p.text), StrokeKind::Middle);
        let clicked = resp.clicked();
        resp.on_hover_text_at_pointer(words(hit, table, board));
        if !clicked { return None; }
        let Some(b) = bit else { return Some(Err("Select a port bit in the table first, then click its part on the picture.".into())) };
        Some(give(hit, b, table, board).ok_or(format!("{} is an {} of the design: this part cannot take it.", b.name, if b.input { "input" } else { "output" })))
    }
}

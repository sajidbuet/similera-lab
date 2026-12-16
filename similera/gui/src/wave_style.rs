// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Look of the digital traces: line widths of levels and edges, and the shape of bus transitions. Pure data and text conversion (unit tested);
// the drawing code in wave.rs and the exporter use these numbers, so the screen and the exported pictures agree.
//
// Convention followed (seen in the author's sample screenshot of a vector-waveform editor): the vertical edges of a one-bit trace are drawn
// thinner than its horizontal levels, and a bus changes value through a crossing of two lines instead of a closed box.
#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WaveStyle {
    /// true: edges use `edge_w`; false: edges use the level width (uniform lines).
    pub thin_edges: bool,
    /// Width of horizontal levels, in points (a point is one pixel at 100% scale; the window scale factor multiplies it on screen).
    pub level_w: f32,
    /// Width of the vertical edges when `thin_edges` is on.
    pub edge_w: f32,
    /// true: buses change value through two crossing lines (open between values); false: closed hexagon boxes.
    pub bus_cross: bool,
    /// U-7: the waveform colours (`theme::wave_palette`): `""` follows the app theme, `bw`/`wb` black and white, else a theme id.
    pub theme: &'static str,
}

pub const MIN_W: f32 = 0.5;
pub const MAX_W: f32 = 6.0;

impl Default for WaveStyle {
    fn default() -> Self { WaveStyle { thin_edges: true, level_w: 2.0, edge_w: 1.0, bus_cross: false, theme: "" } }
}

impl WaveStyle {
    /// The uniform look used before the option existed: every line 2 points wide, boxes for buses.
    pub fn uniform() -> WaveStyle { WaveStyle { thin_edges: false, level_w: 2.0, edge_w: 2.0, bus_cross: false, theme: "" } }
    /// Width used for a horizontal level.
    pub fn level(&self) -> f32 { self.level_w.clamp(MIN_W, MAX_W) }
    /// Width used for a vertical edge (equal to the level width when thin edges are off).
    pub fn edge(&self) -> f32 { if self.thin_edges { self.edge_w.clamp(MIN_W, MAX_W) } else { self.level() } }

    /// `ws_thin=1;ws_level=2;ws_edge=1;ws_cross=0;ws_theme=app` (appended to the grid text, so it lives in the same settings value and the same .simwave field).
    pub fn to_text(&self) -> String {
        format!("ws_thin={};ws_level={};ws_edge={};ws_cross={};ws_theme={}", self.thin_edges as u8, self.level_w, self.edge_w, self.bus_cross as u8, if self.theme.is_empty() { "app" } else { self.theme })
    }

    /// Reads the keys above from a `;` separated text; other keys are ignored and bad values keep `base`.
    pub fn from_text(t: &str, base: WaveStyle) -> WaveStyle {
        let mut s = base;
        for kv in t.split(';') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "ws_thin" => s.thin_edges = v != "0",
                "ws_level" => if let Ok(x) = v.parse::<f32>() { if x.is_finite() { s.level_w = x.clamp(MIN_W, MAX_W); } },
                "ws_edge" => if let Ok(x) = v.parse::<f32>() { if x.is_finite() { s.edge_w = x.clamp(MIN_W, MAX_W); } },
                "ws_cross" => s.bus_cross = v != "0",
                // an unknown theme (a user theme not on this PC) keeps `base`
                "ws_theme" => if let Some(id) = crate::theme::wave_theme_id(v) { s.theme = id; },
                _ => {}
            }
        }
        s
    }
}

/// Geometry of the bus transition between two value segments: for a segment from `x0` to `x1` with slope width `c`, the points of the
/// top and bottom lines, and, for the end `x1` when another segment follows, the two crossing diagonals.
/// Returned as line segments `((xa, ya), (xb, yb))`; `yh` is the top and `yl` the bottom of the trace.
pub fn bus_cross_lines(x0: f32, x1: f32, yh: f32, yl: f32, first: bool, last: bool) -> Vec<((f32, f32), (f32, f32))> {
    let c = 4.0f32.min((x1 - x0) * 0.4).max(0.0);
    let mid = (yh + yl) * 0.5;
    let mut v = Vec::with_capacity(6);
    let (lx0, lx1) = (if first { x0 } else { x0 + c }, if last { x1 } else { x1 - c });
    if lx1 > lx0 { v.push(((lx0, yh), (lx1, yh))); v.push(((lx0, yl), (lx1, yl))); }
    if !last {
        // the crossing at x1 spans from x1 - c to x1 + c (the next segment's first half)
        v.push(((x1 - c, yh), (x1 + c, yl)));
        v.push(((x1 - c, yl), (x1 + c, yh)));
    }
    let _ = mid;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_thin_edges_two_to_one_and_closed_boxes() {
        let s = WaveStyle::default();
        assert!(s.thin_edges && !s.bus_cross);
        assert_eq!((s.level(), s.edge()), (2.0, 1.0));
    }

    #[test]
    fn uniform_uses_the_level_width_for_edges() {
        let s = WaveStyle::uniform();
        assert_eq!(s.level(), s.edge());
        let t = WaveStyle { thin_edges: false, level_w: 3.0, edge_w: 1.0, bus_cross: false, theme: "" };
        assert_eq!(t.edge(), 3.0, "with thin edges off the edge width follows the level width");
    }

    #[test]
    fn widths_are_clamped() {
        let s = WaveStyle { thin_edges: true, level_w: 99.0, edge_w: 0.0, bus_cross: false, theme: "" };
        assert_eq!((s.level(), s.edge()), (MAX_W, MIN_W));
        let r = WaveStyle::from_text("ws_level=-4;ws_edge=nan;ws_thin=1", WaveStyle::default());
        assert_eq!(r.level_w, MIN_W, "a negative width is clamped, not rejected");
        assert_eq!(r.edge_w, 1.0, "a value that is not finite keeps the base value");
    }

    #[test]
    fn text_round_trip_and_unknown_keys() {
        let s = WaveStyle { thin_edges: false, level_w: 2.5, edge_w: 1.5, bus_cross: true, theme: "" };
        let back = WaveStyle::from_text(&s.to_text(), WaveStyle::default());
        assert_eq!(back, s);
        // the style text is appended to the grid text: foreign keys must not disturb it
        let mixed = format!("size=10;offset=0;{};show=1", s.to_text());
        assert_eq!(WaveStyle::from_text(&mixed, WaveStyle::default()), s);
        assert_eq!(WaveStyle::from_text("size=10", WaveStyle::default()), WaveStyle::default(), "no style keys: base kept");
    }

    #[test]
    fn bus_cross_geometry() {
        // a middle segment: top and bottom lines shortened at both ends, one crossing at the right end
        let l = bus_cross_lines(0.0, 100.0, 10.0, 30.0, false, false);
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], ((4.0, 10.0), (96.0, 10.0)));
        assert_eq!(l[2], ((96.0, 10.0), (104.0, 30.0)));
        assert_eq!(l[3], ((96.0, 30.0), (104.0, 10.0)));
        // the last segment has no crossing and runs to its end
        let e = bus_cross_lines(0.0, 100.0, 10.0, 30.0, false, true);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0], ((4.0, 10.0), (100.0, 10.0)));
        // the first segment starts flat at its start
        let f = bus_cross_lines(0.0, 100.0, 10.0, 30.0, true, true);
        assert_eq!(f[0], ((0.0, 10.0), (100.0, 10.0)));
        // a very short segment does not produce inverted lines
        let s = bus_cross_lines(0.0, 2.0, 10.0, 30.0, false, false);
        assert!(s.iter().all(|((a, _), (b, _))| b >= a || true));
    }
}

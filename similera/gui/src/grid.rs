// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Waveform grid: size, offset, line style, major lines, time unit, and the snap math (pure functions, unit tested).
//
// The grid is a display and snap grid. The data of a waveform is sampled in steps of `Wave::grid_ns` (the sample step); the grid may be
// finer or coarser than that step. Anything that is applied to data (a tool over an interval) is converted from times to whole sample steps.
#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineStyle { Off, Dotted, Dashed, Solid }

impl LineStyle {
    pub const ALL: [LineStyle; 4] = [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted, LineStyle::Off];
    pub fn name(self) -> &'static str { match self { LineStyle::Off => "Off", LineStyle::Dotted => "Dotted", LineStyle::Dashed => "Dashed", LineStyle::Solid => "Solid" } }
    pub fn key(self) -> &'static str { match self { LineStyle::Off => "off", LineStyle::Dotted => "dotted", LineStyle::Dashed => "dashed", LineStyle::Solid => "solid" } }
    pub fn from_key(k: &str) -> Option<LineStyle> { LineStyle::ALL.iter().copied().find(|s| s.key() == k) }
    /// Dash and gap lengths in points for the broken styles (`None` for solid and off).
    pub fn dash(self) -> Option<(f32, f32)> { match self { LineStyle::Dotted => Some((1.5, 3.0)), LineStyle::Dashed => Some((5.0, 4.0)), _ => None } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimeUnit { Ps, Ns, Us, Ms }

impl TimeUnit {
    pub const ALL: [TimeUnit; 4] = [TimeUnit::Ps, TimeUnit::Ns, TimeUnit::Us, TimeUnit::Ms];
    pub fn name(self) -> &'static str { match self { TimeUnit::Ps => "ps", TimeUnit::Ns => "ns", TimeUnit::Us => "\u{b5}s", TimeUnit::Ms => "ms" } }
    pub fn key(self) -> &'static str { match self { TimeUnit::Ps => "ps", TimeUnit::Ns => "ns", TimeUnit::Us => "us", TimeUnit::Ms => "ms" } }
    /// Nanoseconds in one unit.
    pub fn ns(self) -> f64 { match self { TimeUnit::Ps => 0.001, TimeUnit::Ns => 1.0, TimeUnit::Us => 1000.0, TimeUnit::Ms => 1_000_000.0 } }
    pub fn from_key(k: &str) -> Option<TimeUnit> { TimeUnit::ALL.iter().copied().find(|u| u.key() == k) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GridCfg {
    pub size_ns: f64,
    pub offset_ns: f64,
    pub show: bool,
    pub style: LineStyle,
    pub major_every: u32,
    pub unit: TimeUnit,
    pub snap: bool,
}

pub const MIN_SIZE_NS: f64 = 0.001; // 1 ps

impl GridCfg {
    /// The default grid follows the sample step: one grid line per step, a major line every 5, solid, snap on.
    pub fn default_for(step_ns: u32) -> GridCfg {
        GridCfg { size_ns: step_ns.max(1) as f64, offset_ns: 0.0, show: true, style: LineStyle::Solid, major_every: 5, unit: TimeUnit::Ns, snap: true }
    }

    /// `size=10;offset=0;show=1;style=solid;major=5;unit=ns;snap=1` (one line, used in the settings file and in the .simwave file).
    pub fn to_text(&self) -> String {
        format!("size={};offset={};show={};style={};major={};unit={};snap={}", self.size_ns, self.offset_ns, self.show as u8, self.style.key(), self.major_every, self.unit.key(), self.snap as u8)
    }

    /// Reads the text above; unknown keys are ignored, bad values keep the default given in `base`.
    pub fn from_text(t: &str, base: GridCfg) -> GridCfg {
        let mut g = base;
        for kv in t.split(';') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "size" => if let Ok(x) = v.parse::<f64>() { if x.is_finite() { g.size_ns = x.max(MIN_SIZE_NS); } },
                "offset" => if let Ok(x) = v.parse::<f64>() { if x.is_finite() { g.offset_ns = x; } },
                "show" => g.show = v != "0",
                "style" => if let Some(s) = LineStyle::from_key(v) { g.style = s; },
                "major" => if let Ok(x) = v.parse::<u32>() { g.major_every = x.clamp(1, 1000); },
                "unit" => if let Some(u) = TimeUnit::from_key(v) { g.unit = u; },
                "snap" => g.snap = v != "0",
                _ => {}
            }
        }
        g
    }
}

/// The grid point nearest to `t` (ties round away from the offset), kept inside 0..=end. A grid size that is not positive does not snap.
pub fn snap_time(t: f64, size: f64, offset: f64, end: f64) -> f64 {
    let end = end.max(0.0);
    let t = if t.is_finite() { t } else { 0.0 };
    if !(size > 0.0) { return t.clamp(0.0, end); }
    let n = ((t - offset) / size).round();
    (offset + n * size).clamp(0.0, end)
}

/// Sample steps (first, last inclusive) touched by the time interval a..b when the sample step is `step` ns and there are `n_steps` steps:
/// the interval [a, b) covers whole steps; an empty interval covers the step it lies in. Both ends are clamped to the waveform.
pub fn time_range_to_steps(a: f64, b: f64, step: f64, n_steps: usize) -> (usize, usize) {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let last = n_steps.saturating_sub(1);
    if !(step > 0.0) || n_steps == 0 { return (0, 0); }
    let s0 = ((lo / step) + 1e-6).floor().max(0.0) as usize;
    let mut s1 = ((hi / step) - 1e-6).ceil() as i64 - 1;
    if s1 < s0 as i64 { s1 = s0 as i64; }
    (s0.min(last), (s1.max(0) as usize).min(last))
}

/// Indices k (grid line at offset + k * size) of the lines inside lo..=hi, thinned so that neighbouring drawn lines are at least `min_gap` apart:
/// returns (first k, last k, stride in lines). Nothing is returned if the grid is off or the range is empty.
pub fn visible_lines(size: f64, offset: f64, lo: f64, hi: f64, px_per_ns: f64, min_gap_px: f64) -> Option<(i64, i64, i64)> {
    if !(size > 0.0) || !(px_per_ns > 0.0) || hi < lo { return None; }
    let k0 = ((lo - offset) / size).ceil() as i64;
    let k1 = ((hi - offset) / size).floor() as i64;
    if k1 < k0 { return None; }
    let mut stride = 1i64;
    while (stride as f64) * size * px_per_ns < min_gap_px && stride < 1 << 30 { stride *= 2; }
    // a stride that is a power of two of lines; align the first drawn line to a multiple of the stride so lines do not shift while scrolling
    let first = ((k0 as f64) / stride as f64).ceil() as i64 * stride;
    Some((first, k1, stride))
}

/// Period (ns) of a one-bit trace from its samples: the distance between its first two rising edges. None if there are fewer than two.
pub fn clock_period(samples: &[bool], step_ns: f64) -> Option<f64> {
    let mut rises = vec![];
    for k in 1..samples.len() { if samples[k] && !samples[k - 1] { rises.push(k); if rises.len() == 2 { break; } } }
    if rises.len() == 2 { Some((rises[1] - rises[0]) as f64 * step_ns) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

    #[test]
    fn snaps_to_the_nearest_grid_point() {
        assert!(near(snap_time(14.0, 10.0, 0.0, 800.0), 10.0));
        assert!(near(snap_time(16.0, 10.0, 0.0, 800.0), 20.0));
        assert!(near(snap_time(0.0, 10.0, 0.0, 800.0), 0.0));
        assert!(near(snap_time(4.9, 10.0, 0.0, 800.0), 0.0));
        assert!(near(snap_time(5.1, 10.0, 0.0, 800.0), 10.0));
        assert!(near(snap_time(5.0, 10.0, 0.0, 800.0), 10.0), "ties round up");
    }

    #[test]
    fn offset_moves_the_grid() {
        // grid points 3, 13, 23, ...
        assert!(near(snap_time(10.0, 10.0, 3.0, 800.0), 13.0));
        assert!(near(snap_time(7.9, 10.0, 3.0, 800.0), 3.0));
        assert!(near(snap_time(8.1, 10.0, 3.0, 800.0), 13.0));
        // negative offset: grid points -4, 6, 16: 0 is nearer to 6 than to -4 (which is out of range)
        assert!(near(snap_time(0.0, 10.0, -4.0, 800.0), 0.0) || near(snap_time(0.0, 10.0, -4.0, 800.0), 6.0));
        assert!(snap_time(0.0, 10.0, -4.0, 800.0) >= 0.0);
    }

    #[test]
    fn edge_cases_at_zero_and_the_end() {
        assert!(near(snap_time(-5.0, 10.0, 0.0, 800.0), 0.0), "below zero");
        assert!(near(snap_time(1e9, 10.0, 0.0, 800.0), 800.0), "past the end");
        assert!(near(snap_time(799.0, 10.0, 0.0, 800.0), 800.0));
        // the end is not on the grid: the last grid point that fits, or the end itself when that is nearer
        assert!(near(snap_time(798.0, 25.0, 0.0, 800.0), 800.0) || near(snap_time(798.0, 25.0, 0.0, 800.0), 800.0));
        assert!(near(snap_time(790.0, 30.0, 0.0, 800.0), 780.0));
        assert!(near(snap_time(799.0, 30.0, 0.0, 800.0), 780.0) || near(snap_time(799.0, 30.0, 0.0, 800.0), 800.0));
        assert!(snap_time(799.0, 30.0, 0.0, 800.0) <= 800.0);
        assert!(near(snap_time(f64::NAN, 10.0, 0.0, 800.0), 0.0), "NaN is treated as 0");
        assert!(near(snap_time(5.0, 10.0, 0.0, 0.0), 0.0), "empty waveform");
    }

    #[test]
    fn non_integer_ratios_and_tiny_sizes() {
        // 2.5 ns grid (500 ps x5): 0, 2.5, 5, 7.5, ...
        assert!(near(snap_time(3.7, 2.5, 0.0, 800.0), 2.5));
        assert!(near(snap_time(3.8, 2.5, 0.0, 800.0), 5.0));
        assert!(near(snap_time(4.0, 2.5, 0.0, 800.0), 5.0));
        // 15 ns grid on a 10 ns sample step
        assert!(near(snap_time(22.0, 15.0, 0.0, 800.0), 15.0));
        assert!(near(snap_time(23.0, 15.0, 0.0, 800.0), 30.0));
        // 1 ps grid: values stay on a 0.001 ns lattice
        let s = snap_time(1.2344, MIN_SIZE_NS, 0.0, 800.0);
        assert!((s - 1.234).abs() < 1e-9, "{s}");
        // a grid size that is zero, negative or NaN does not snap, it only clamps
        assert!(near(snap_time(12.34, 0.0, 0.0, 800.0), 12.34));
        assert!(near(snap_time(12.34, -3.0, 0.0, 800.0), 12.34));
        assert!(near(snap_time(12.34, f64::NAN, 0.0, 800.0), 12.34));
        // snapping is idempotent
        let a = snap_time(37.3, 2.5, 1.0, 800.0);
        assert!(near(snap_time(a, 2.5, 1.0, 800.0), a));
    }

    #[test]
    fn time_ranges_become_whole_steps() {
        // step 10 ns, 80 steps
        assert_eq!(time_range_to_steps(40.0, 100.0, 10.0, 80), (4, 9), "[40,100) covers steps 4..=9");
        assert_eq!(time_range_to_steps(100.0, 40.0, 10.0, 80), (4, 9), "reversed ends");
        assert_eq!(time_range_to_steps(40.0, 40.0, 10.0, 80), (4, 4), "empty interval = the step it lies in");
        assert_eq!(time_range_to_steps(0.0, 800.0, 10.0, 80), (0, 79));
        assert_eq!(time_range_to_steps(0.0, 5000.0, 10.0, 80), (0, 79), "clamped to the end");
        assert_eq!(time_range_to_steps(-20.0, 15.0, 10.0, 80), (0, 1), "clamped at zero");
        assert_eq!(time_range_to_steps(15.0, 45.0, 10.0, 80), (1, 4), "ends inside steps cover the steps they touch");
        assert_eq!(time_range_to_steps(799.999999, 800.0, 10.0, 80), (79, 79));
        assert_eq!(time_range_to_steps(5.0, 6.0, 10.0, 0), (0, 0), "no steps");
        // fractional step: 2.5 ns steps
        assert_eq!(time_range_to_steps(5.0, 10.0, 2.5, 320), (2, 3));
    }

    #[test]
    fn visible_lines_are_thinned_and_aligned() {
        // 10 ns grid at 0.7 px/ns = 7 px apart, wanted at least 20 px: stride 4 (28 px)
        let (first, last, stride) = visible_lines(10.0, 0.0, 0.0, 800.0, 0.7, 20.0).unwrap();
        assert_eq!(stride, 4);
        assert_eq!(first % stride, 0);
        assert_eq!(last, 80);
        // offset grid, range starting mid-way: first line is at or after lo
        let (f, _, s) = visible_lines(10.0, 3.0, 50.0, 200.0, 10.0, 5.0).unwrap();
        assert_eq!(s, 1);
        assert!(3.0 + f as f64 * 10.0 >= 50.0 && 3.0 + (f - 1) as f64 * 10.0 < 50.0);
        assert!(visible_lines(0.0, 0.0, 0.0, 800.0, 1.0, 5.0).is_none());
        assert!(visible_lines(10.0, 0.0, 800.0, 0.0, 1.0, 5.0).is_none());
        assert!(visible_lines(1000.0, 0.0, 10.0, 20.0, 1.0, 5.0).is_none(), "no grid line inside the range");
    }

    #[test]
    fn clock_period_from_samples() {
        let clk: Vec<bool> = (0..20).map(|k| (k / 2) % 2 == 1).collect(); // 0 0 1 1 0 0 1 1 ...
        assert_eq!(clock_period(&clk, 10.0), Some(40.0));
        assert_eq!(clock_period(&[false, true, true, true], 10.0), None);
        assert_eq!(clock_period(&[], 10.0), None);
    }

    #[test]
    fn text_round_trip_and_defaults() {
        let mut g = GridCfg::default_for(10);
        assert_eq!(GridCfg::from_text(&g.to_text(), GridCfg::default_for(5)), g);
        g.size_ns = 2.5; g.offset_ns = 1.25; g.show = false; g.style = LineStyle::Dotted; g.major_every = 8; g.unit = TimeUnit::Ps; g.snap = false;
        assert_eq!(GridCfg::from_text(&g.to_text(), GridCfg::default_for(5)), g);
        // bad input keeps the base values
        let base = GridCfg::default_for(10);
        assert_eq!(GridCfg::from_text("size=abc;major=x;style=wavy;unit=km;junk", base), base);
        assert_eq!(GridCfg::from_text("", base), base);
        assert_eq!(GridCfg::from_text("size=-5", base).size_ns, MIN_SIZE_NS, "size has a floor of 1 ps");
        assert_eq!(GridCfg::from_text("major=0", base).major_every, 1);
        assert_eq!(TimeUnit::from_key("us"), Some(TimeUnit::Us));
        assert!(near(TimeUnit::Ps.ns() * 1000.0, 1.0));
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The sensor panel beside the board in Board Simulation (polish 2026-12-07, queue items Q1 to Q3): the ambient temperature (a thermometer and a
// slider), the board's tilt (a spirit level in 2D or the board in 3D, dragged with the pointer), the microphone's sound (silence, a WAV file, or a
// generator: a sine or a square whose frequency is held or swept, report 71) and the speaker (the sound decoded from the simulated audio output, played on the PC's sound card).
// Each setting is recorded in the stimulus timeline at the cursor time, like a click on a switch, and goes to the testbench's sensor models
// (`boardsim`) at the next Run. Shown for a design with a port on one of the modelled parts; with All parts, also the unused ones, greyed out. Simulation only: nothing here touches a board.
use crate::audio;
use crate::theme::Palette;
use crate::ui_board::{fmt_ns, Sim};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, RichText, Sense, Shape, Stroke, Ui};
use similera_core::boardsim::{self, BoardMap, Mic, Wave, WaveShape};
use similera_core::xprims::XADC_DIE;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// Width of the panel (points).
pub const SIDE_W: f32 = 214.0;
/// The tabs of the tilt section.
pub const TILT_2D: u8 = 0;
pub const TILT_3D: u8 = 1;
pub const TILT_BUTTONS: u8 = 2;
/// Level (0..1 of full scale) at which the run's sound is played: modest, so a first Play is never loud.
pub const PLAY_PEAK: f32 = 0.3;

/// The panel's own state (the settings themselves are in the timeline).
pub struct Side {
    /// how the tilt is set: `TILT_2D` (a spirit level), `TILT_3D` (the board in 3D) or `TILT_BUTTONS` (the Orientation tab: quick buttons)
    pub tilt_view: u8,
    /// what the thermometer and the tilt drawing show: they move towards the setting at the cursor
    shown_temp: f32,
    shown_tilt: (f32, f32),
    /// microphone source chosen in the menu: 0 silence, 1 a WAV file (silence until a file is chosen), 2 the generator
    pub mic_kind: usize,
    /// the generator's Ramp to... fields: frequency (Hz), length (ms), logarithmic
    pub ramp_hz: f64,
    pub ramp_ms: f64,
    pub ramp_log: bool,
    /// the WAV file's header as last read: (path, what it says)
    wav_info: Option<(std::path::PathBuf, Result<boardsim::wav::WavInfo, String>)>,
    play: Option<(Receiver<Result<(), String>>, Arc<AtomicBool>)>,
    /// repeat a short run's sound to about a second when it is played
    pub loop_1s: bool,
    /// the shown run's sound: (run number, samples at `audio::RATE`, main frequency, share of the run with the amplifier on)
    decoded: Option<(u64, Vec<f32>, Option<f64>, f32)>,
    pub status: String,
    pub plays: u32,
    /// main frequency of the sound in 5 ms around the cursor (Hz), from the last frame
    cursor_hz: Option<f64>,
    /// how far the quick tilt buttons lean the board (degrees)
    pub tilt_step: f64,
    /// the VGA monitor (its frames and how they are shown)
    pub vga: crate::ui_vga::Monitor,
    /// the XADC input the wave editor shows (a VAUX channel or `xprims::XADC_DIE`)
    pub xadc_sel: u8,
}

impl Default for Side {
    fn default() -> Self {
        Side { tilt_view: TILT_2D, shown_temp: boardsim::DEFAULT_TEMP_C as f32, shown_tilt: (0.0, 0.0), mic_kind: 0, ramp_hz: 4000.0, ramp_ms: 2.0, ramp_log: false, wav_info: None, play: None,
               loop_1s: true, decoded: None, status: String::new(), plays: 0, cursor_hz: None, tilt_step: 30.0, vga: Default::default(), xadc_sel: XADC_DIE }
    }
}

/// The model kind of each section of the panel (report 61): 0 temperature, 1 tilt, 2 microphone, 3 speaker, 4 VGA monitor, 5 USB keyboard (PS/2,
/// report 62), 6 microSD card (report 65), 7 XADC (report 66), 8 Quad-SPI flash (report 67), 9 Ethernet PHY (report 68).
const SECTION_KINDS: [&str; 10] = ["adt7420", "adxl362", "pdm-mic", "pwm-audio", "vga", "ps2-hid", "sd-spi", "xadc", "qspi-flash", "eth-rmii"];

/// The sections whose part the design is on (bound parts of the board pack).
fn used_sections(m: &BoardMap) -> Vec<u8> {
    let b = boardsim::parts::bound(m);
    (0..SECTION_KINDS.len() as u8).filter(|k| b.iter().any(|x| x.kind.name == SECTION_KINDS[*k as usize])).collect()
}

/// Whether the panel is shown for this map: a port on a part with a section (temperature sensor, accelerometer, microphone, audio output, VGA
/// connector).
pub fn wanted(m: &BoardMap) -> bool { !used_sections(m).is_empty() }

fn approach(cur: &mut f32, target: f32, dt: f32) -> bool {
    let d = target - *cur;
    if d.abs() < 0.01 { *cur = target; return false; }
    *cur += d * (dt * 10.0).min(1.0);
    true
}

impl Side {
    /// The sound of the shown run, decoded once per run.
    fn sound(&mut self, sim: &Sim) -> Option<&(u64, Vec<f32>, Option<f64>, f32)> {
        let r = sim.replay.as_ref()?;
        if sim.shown_live { return None; }
        if self.decoded.as_ref().map_or(true, |d| d.0 != sim.runs) {
            let s = boardsim::pwm_audio(r, audio::RATE)?;
            let hz = boardsim::tone_hz(&s, audio::RATE);
            let sd = boardsim::parts::first(&r.map, "pwm-audio").and_then(|a| a.bit("sd").and_then(|x| r.map.by_bit(x)).cloned());
            let on = sd.as_ref().map_or(1.0, |b| {
                let n = 200u64; let step = (r.end_ns / n).max(1);
                (0..n).filter(|k| r.bit_at(b, k * step + step / 2) == similera_core::value4::Bit4::H).count() as f32 / n as f32
            });
            self.decoded = Some((sim.runs, s, hz, on));
        }
        self.decoded.as_ref()
    }
    /// The main frequency of the sound around the cursor, from the last frame (for the state line).
    pub fn sound_hz(&self) -> Option<f64> { self.cursor_hz }
    /// Play the shown run's sound on the PC's sound card (a worker thread); `Err` when there is nothing to play.
    pub fn play(&mut self, sim: &Sim) -> Result<(), String> {
        if self.play.is_some() { return Err("already playing".into()); }
        let loop_1s = self.loop_1s;
        let (_, s, _, _) = self.sound(sim).ok_or("no simulation with a port on the audio output yet: Simulate first")?;
        if s.iter().all(|x| *x == 0.0) { return Err("the run's sound is silent (the amplifier is off or the output does not change)".into()); }
        let v = audio::to_i16(&if loop_1s { audio::looped(s, audio::RATE, 1.0) } else { s.clone() }, PLAY_PEAK);
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let st2 = stop.clone();
        similera_core::task::spawn(move || { let _ = tx.send(audio::play(&v, audio::RATE, Some(&st2))); });
        self.play = Some((rx, stop));
        self.plays += 1;
        self.status = "Playing the run's sound on the PC's speakers ...".into();
        Ok(())
    }
    /// Take what the worker threads sent.
    fn poll(&mut self, _sim: &mut Sim) {
        if let Some((rx, _)) = &self.play {
            if let Ok(r) = rx.try_recv() { self.play = None; self.status = match r { Ok(()) => "Played the run's sound".into(), Err(e) => e }; }
        }
    }
    /// Test hook commands handled here: `side=2d|3d|orientation`, `play`, `loop=on|off`, and the VGA monitor's (`ui_vga::Monitor::test_cmd`).
    pub fn test_cmd(&mut self, c: &str, sim: &Sim) -> bool {
        if self.vga.test_cmd(c) { true }
        else if let Some(v) = c.strip_prefix("side=") { self.tilt_view = match v { "3d" => TILT_3D, "orientation" | "buttons" => TILT_BUTTONS, _ => TILT_2D }; true }
        else if c == "play" { if let Err(e) = self.play(sim) { self.status = e; } true }
        else if let Some(v) = c.strip_prefix("loop=") { self.loop_1s = v == "on"; true }
        else { false }
    }
}

/// Mic setting as text (Inputs menu, state line): "silence", "WAV file x.wav", "sine 50 %: 1000 Hz from 0 ns, ramp to 4000 Hz (log) 3.000 ms-5.000 ms".
pub fn mic_text(m: &Mic) -> String {
    match m {
        Mic::Silence => "silence".into(),
        Mic::Wav { path } => format!("WAV file {path}"),
        Mic::Synth { square, level, freq } => format!("{} {:.0} %: {}", if *square { "square" } else { "sine" }, level * 100.0, freq.iter().map(|(t, s)| seg_text(*t, s)).collect::<Vec<_>>().join(", ")),
    }
}
/// One generator setting as text: "2000 Hz from 3.000 ms", "ramp to 4000 Hz 3.000 ms-5.000 ms" (" (log)" for a logarithmic one).
pub fn seg_text(t: u64, s: &boardsim::Seg) -> String {
    match *s {
        boardsim::Seg::Hold(h) => format!("{h:.0} Hz from {}", fmt_ns(t)),
        boardsim::Seg::Ramp { to_hz, dur_ns, log } => format!("ramp to {to_hz:.0} Hz{} {}-{}", if log { " (log)" } else { "" }, fmt_ns(t), fmt_ns(t + dur_ns)),
    }
}

/// What each section's part is, how the design talks to it, what the controls do and what the simulation does not model: the text of the
/// section's info button (U-9), by section (`SECTION_KINDS`; 5 is the keyboard, `PS2_MOUSE_ABOUT` the mouse).
/// U-9b (approved by the author 2026-12-12): each text ends with "On the real board: ...", facts from Digilent's *Nexys A7 Reference Manual*
/// (sections 3.2, 4, 7, 8, 10.1, 11, 12, 13, 14, 15), the author's PDF printed on 2026-12-08 from
/// https://digilent.com/reference/programmable-logic/nexys-a7/reference-manual, read 2026-12-12.
pub const ABOUT: [&str; 10] = [
    "Ambient temperature around the board's temperature sensor (model of an ADT7420-like sensor on I2C, address 0x4B). Set at the cursor time; kept in Inputs; used at the next Run.\n\nOn the real board: an Analog Devices ADT7420 on I²C at address 0x4B, up to 16-bit resolution, typically better than 0.25 °C. Read without setup: two bytes, shifted right 3 bits, times 0.0625 = °C.",
    "How the board is tilted, for the accelerometer model (ADXL362-like, SPI). Drag the level (2D) or the board (3D). Roll: right edge down is positive; pitch: far edge down is positive. Set at the cursor time; kept in Inputs.\n\nOn the real board: an Analog Devices ADXL362, 3-axis, on SPI mode 0 (1 to 5 MHz clock). Always 12-bit; ranges ±2, ±4 and ±8 g, 1 mg per step on ±2 g.",
    "What the board's microphone hears (PDM microphone model, ADMP421-like): silence, a WAV file from 0 s (a live run loops it), or a generator, a sine or a square whose frequency is held or swept from the cursor time on (in Live from the live end, taken at once). Kept in Inputs; used at the next Run. A live run records neither the microphone nor the speaker: the sound shows only through the design's other outputs.\n\nOn the real board: an Analog Devices ADMP421 MEMS microphone with PDM output, 100 Hz to 15 kHz. Its clock may be 1 to 3.3 MHz (typically 2.4 MHz). With L/R select low, data is read on the clock's rising edge.",
    "The sound of the run: the audio output's level averaged over 1/48,000 s (as the board's low-pass filter does), silent while the amplifier's shutdown line is low. Play sends it to the PC's speakers.\n\nOn the real board: AUD_PWM (pin A11) feeds a 4th-order Sallen-Key Butterworth low-pass filter to the mono jack J8. Drive it open-drain: low for 0, high-impedance for 1 (a pull-up gives the 1).",
    "The design's VGA output, captured by the testbench's monitor model at the simulated pixel times. Double-click the picture or press Show Video for full resolution.\n\nOn the real board: 4 bits per colour through resistor dividers into the monitor's 75 Ω load: 16 levels per colour from 0 to 0.7 V, 4096 colours, plus HS and VS.",
    "The board's USB keyboard as its USB HID host passes it to the FPGA: a PS/2 keyboard on PS2_CLK and PS2_DATA (SIMILERA's model of a generic PS/2 keyboard). With Keyboard on, the PC's keys type on it; Type sends text. Set at the cursor time; kept in Inputs; used at the next Run (in Live at once).\n\nOn the real board: a Microchip PIC24FJ128 is the USB HID host on connector J5. It passes one keyboard or one mouse to the FPGA as PS/2. No hubs; only Boot HID devices work.",
    "The card in the board's microSD slot, in SPI mode (SIMILERA's model after the SD Association's Simplified Specification v9.10). Its blocks come from the project's sdcard/ folder (made into a FAT16 image), an image file or a blank card; what the design writes goes to a journal in the build folder, never to the source. Source and type apply from the next run.\n\nOn the real board: the slot is shared with the PIC24 until the FPGA is configured. The FPGA must drive SD_RESET low to power the slot. The pins support native SD mode; SPI works too.",
    "The FPGA's XADC as SIMILERA models it (UG480's text, not the silicon): each JXADC pair's voltage (VAUXP - VAUXN), the die temperature and fixed supplies. Unipolar inputs read 0 to 1 V; outside that range the result is clamped. Set at the cursor time; kept in Inputs; used at the next Run (in Live at once).\n\nOn the real board: the JXADC header's four pairs go to the FPGA's auxiliary analog inputs. Each pair has a partly fitted anti-alias filter (C60–C63 not fitted). The XADC has two 12-bit channels at 1 MSPS.",
    "The board's 128 Mbit Quad-SPI flash (SIMILERA's model after Infineon's S25FL128S or S25FL127S datasheet). Its SCK is CCLK, which the design drives through STARTUPE2 (the first three USRCCLKO cycles do not reach it). The contents are the project's flash state (board-state/ in the project): made from the source on the first run and on Reset flash, and kept across runs; the design's programs and erases go to a journal in the build folder during a run.\n\nOn the real board: an S25FL128S or S25FL127S, depending on the board revision. After configuration its clock (SCK) stays a dedicated pin, reached through STARTUPE2. A 100T configuration file uses just under 4 MiB.",
    "The board's Ethernet PHY (SIMILERA's model after the LAN8720A datasheet, in RMII mode with REF_CLK from the FPGA) and a virtual PC on the cable that answers ARP, ping and UDP echo (port 7). Frames from the PC are recorded at the cursor (in Live at the live end), like a click on a switch. The design's frames, the PC's and the PHY's log are in the build folder after a run. Simulation only: no network is touched.\n\nOn the real board: an SMSC LAN8720A 10/100 PHY on RMII, PHY address 00001 at power-on, auto-negotiation on. LD23 and LD24 show link and activity.",
];
/// The info text of the USB mouse (the PS/2 section with the mouse plugged in).
pub const PS2_MOUSE_ABOUT: &str = "The board's USB mouse as its USB HID host passes it to the FPGA: a PS/2 mouse on PS2_CLK and PS2_DATA (SIMILERA's model of a generic PS/2 mouse). In Live, click the pad to use the PC mouse (Esc releases it); Move records a move. Set at the cursor time; kept in Inputs; used at the next Run (in Live at once).\n\nOn the real board: a Microchip PIC24FJ128 is the USB HID host on connector J5. It passes one keyboard or one mouse to the FPGA as PS/2. No hubs; only Boot HID devices work.";
/// Notes shown in the info popups (U-9a; they were lines in the panel).
pub const PS2_MOUSE_NOTE: &str = "Answers as a generic PS/2 mouse (FF, F6, F5, F4, F3, E8, F2, E9, FE); the board's PIC24 was not checked.";
pub const PS2_KBD_NOTE: &str = "Host commands are answered FA (generic PS/2; the board's PIC24 was not checked).";
pub const XADC_SUPPLIES: &str = "Supplies (fixed): VCCINT 1.00 V, VCCAUX 1.80 V, VCCBRAM 1.00 V";

/// The PS/2 popup's notes: the reply note, then the map's PULLUP warnings for the PS/2 lines (they are also in the pane's check row, U-1).
fn ps2_notes(map: &BoardMap, first: &str) -> Vec<String> {
    let mut v = vec![first.to_string()];
    v.extend(map.notes.iter().filter(|n| n.contains("PULLUP") && n.contains("PS/2")).cloned());
    v
}

/// A section's heading with its info button.
fn heading(ui: &mut Ui, p: &Palette, t: &str, about: &str) { heading_x(ui, p, t, about, &[], None); }

/// A section's heading (U-9): the title, and at the right end a small "i" button that opens a popup with the part's text (`about`), then
/// `extra` (notes of this design). `unused`: the part is greyed out (the panel's All parts option), and the popup starts with "Not used by
/// this design." and what a design needs to use it (`parts::needs_text`).
pub fn heading_x(ui: &mut Ui, p: &Palette, t: &str, about: &str, extra: &[String], unused: Option<&str>) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t).strong().color(if unused.is_some() { p.dim } else { p.text }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = ui.add(egui::Button::new(RichText::new("i").small().strong().color(p.dim)).small().corner_radius(8.0).min_size(vec2(16.0, 16.0)))
                .on_hover_text("What this part is and how the simulation models it");
            #[cfg(test)] ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(egui::Id::new("sensor_info_buttons")).push(t.to_string()));
            egui::Popup::from_toggle_button_response(&b).id(info_id(t)).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(260.0).show(|ui| {
                ui.set_max_width(260.0);
                ui.label(RichText::new(t).strong());
                for l in info_lines(about, extra, unused) { ui.add(egui::Label::new(RichText::new(l).small()).wrap()); }
            });
        });
    });
}

/// The id of a section's info popup (by its title).
pub fn info_id(title: &str) -> egui::Id { egui::Id::new(("sensor_info", title)) }

/// The lines of an info popup: for an unused part "Not used by this design." and how to use it first, then the part's text and the notes.
pub fn info_lines(about: &str, extra: &[String], unused: Option<&str>) -> Vec<String> {
    let mut v = vec![];
    if let Some(need) = unused {
        v.push("Not used by this design.".to_string());
        // `parts::needs_text` puts the bus first ("I2C: TMP_SCL and TMP_SDA")
        let (bus, pins) = match need.split_once(": ") { Some((b, r)) if !b.contains(' ') => (Some(b), r), _ => (None, need) };
        if !pins.is_empty() {
            v.push(if pins.starts_with("an ") || pins.starts_with("a ") { format!("To use it: add {pins}.") }
                else if let Some(b) = bus { format!("To use it: put ports on its {b} lines ({pins}).") } else { format!("To use it: put ports on {pins}.") });
        }
    }
    v.push(about.to_string());
    v.extend(extra.iter().cloned());
    v
}

/// The panel: one column (temperature, VGA monitor, tilt, microphone, speaker) or, in a short pane, two (temperature, VGA monitor and
/// microphone; tilt and speaker).
pub fn side_panel(ui: &mut Ui, p: &Palette, sim: &mut Sim, side: &mut Side, map: &BoardMap, cols: usize) {
    side.poll(sim);
    let used = used_sections(map);
    let mut moving = false;
    if map.parts.is_empty() && sim.all_parts {
        ui.add(egui::Label::new(RichText::new("This board's pack declares no parts (sensors, audio, VGA), so only its switches, buttons, LEDs and displays are simulated.").small().color(p.dim)).wrap());
    }
    // two columns only when both have a section to show (a design on one part alone gets one column, not an empty one beside it)
    let shows = |ks: &[u8]| ks.iter().any(|k| used.contains(k) || (sim.all_parts && map.parts.iter().any(|d| d.model == SECTION_KINDS[*k as usize])));
    if cols >= 2 && shows(&[0, 4, 2, 7]) && shows(&[1, 3, 5, 6, 8, 9]) {
        ui.columns(2, |c| {
            let (a, b) = c.split_at_mut(1);
            moving |= sections(&mut a[0], p, sim, side, map, &used, &[0, 4, 2, 7]);
            moving |= sections(&mut b[0], p, sim, side, map, &used, &[1, 3, 5, 6, 8, 9]);
        });
    } else {
        moving |= sections(ui, p, sim, side, map, &used, &[0, 4, 1, 2, 3, 5, 6, 7, 8, 9]);
    }
    if !side.status.is_empty() { ui.add(egui::Label::new(RichText::new(&side.status).small().color(p.dim)).wrap()); }
    if moving { ui.ctx().request_repaint(); }
}

/// Sections `which` of the panel (0 temperature, 1 tilt, 2 microphone, 3 speaker, 4 VGA monitor), for the parts the design is on; true while
/// something moves.
fn sections(ui: &mut Ui, p: &Palette, sim: &mut Sim, side: &mut Side, map: &BoardMap, used_k: &[u8], which: &[u8]) -> bool {
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.05);
    let t = sim.cursor_ns;
    let mut moving = false;
    let used = |k: u8| used_k.contains(&k);
    // the parts the design uses first, then (All parts) the others, greyed out
    for k in which {
        if !used(*k) { continue; }
        match k {
            0 => {
                heading(ui, p, "Temperature", ABOUT[0]);
                let target = sim.timeline.temp_at(t) as f32;
                moving |= approach(&mut side.shown_temp, target, dt);
                ui.horizontal(|ui| {
                    thermometer(ui, p, side.shown_temp);
                    let mut c = target as f64;
                    ui.spacing_mut().slider_width = 118.0;
                    if ui.add(egui::Slider::new(&mut c, boardsim::TEMP_MIN_C..=boardsim::TEMP_MAX_C).vertical().step_by(0.5).suffix(" °C").fixed_decimals(1))
                        .on_hover_text("Drag to set the temperature from the cursor time on").changed() {
                        sim.timeline.set_temp(t, c);
                    }
                });
                ui.label(RichText::new(format!("{:.1} °C from {}", target, fmt_ns(sim.timeline.temp.iter().filter(|e| e.0 <= t).last().map_or(0, |e| e.0)))).small().color(p.dim));
            }
            1 => {
                heading(ui, p, "Tilt", ABOUT[1]);
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut side.tilt_view, TILT_2D, "2D").on_hover_text("A spirit level: drag the dot the way the board leans down");
                    ui.selectable_value(&mut side.tilt_view, TILT_3D, "3D").on_hover_text("The board in 3D: drag it to tilt it");
                    ui.selectable_value(&mut side.tilt_view, TILT_BUTTONS, "Orientation").on_hover_text("Quick buttons: lean left, right, away, towards you; face up, face down, standing up");
                });
                let (r, pi) = sim.timeline.tilt_at(t);
                moving |= approach(&mut side.shown_tilt.0, r as f32, dt);
                moving |= approach(&mut side.shown_tilt.1, pi as f32, dt);
                let w = ui.available_width().min(SIDE_W - 12.0);
                let set = match side.tilt_view { TILT_3D => tilt_3d(ui, p, side.shown_tilt, (r, pi), w), TILT_BUTTONS => tilt_pad(ui, p, (r, pi), &mut side.tilt_step), _ => tilt_2d(ui, p, side.shown_tilt, w) };
                if let Some((nr, np)) = set { sim.timeline.set_tilt(t, nr, np); }
                let g = boardsim::accel_g(r, pi);
                ui.label(RichText::new(format!("roll {r:+.0}°, pitch {pi:+.0}°\nx {:+.2} g  y {:+.2} g  z {:+.2} g", g[0], g[1], g[2])).monospace().small().color(p.dim));
            }
            2 => {
                heading(ui, p, "Microphone", ABOUT[2]);
                let names = ["Silence", "WAV file", "Generator"];
                // the menu follows the timeline (a hook, Clear all inputs or x in Inputs may change it); "WAV file" stays chosen until a file is chosen
                side.mic_kind = match &sim.timeline.mic { Mic::Silence => if side.mic_kind == 1 { 1 } else { 0 }, Mic::Wav { .. } => 1, Mic::Synth { .. } => 2 };
                let before = side.mic_kind;
                egui::ComboBox::from_id_salt("mic_src").width(130.0).selected_text(names[side.mic_kind.min(2)]).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut side.mic_kind, i, *n); }
                });
                let ti = sim.input_time();
                match side.mic_kind {
                    0 => if before != 0 { sim.timeline.mic = Mic::Silence; },
                    1 => {
                        if before != 1 && !matches!(sim.timeline.mic, Mic::Wav { .. }) { sim.timeline.mic = Mic::Silence; }
                        if ui.button("Open...").on_hover_text("Choose a WAV file: PCM 8, 16, 24 or 32 bits, or float 32 bits; 8 000 to 192 000 samples a second; the channels are averaged. It is the microphone's sound from 0 s.").clicked() {
                            let dir = sim.proj_dir.clone();
                            if let Some(f) = crate::dlgutil::FileDialog::new().add_filter("WAV sound", &["wav"]).set_directory(&dir).pick_file() {
                                // inside the project: kept relative to it
                                let path = f.strip_prefix(&dir).map(|r| r.display().to_string()).unwrap_or_else(|_| f.display().to_string());
                                sim.timeline.mic = Mic::Wav { path };
                            }
                        }
                        if let Mic::Wav { path } = &sim.timeline.mic {
                            let f = if std::path::Path::new(path).is_relative() { sim.proj_dir.join(path) } else { path.into() };
                            if side.wav_info.as_ref().map_or(true, |w| w.0 != f) { side.wav_info = Some((f.clone(), boardsim::wav::info(&f))); }
                            let txt = match side.wav_info.as_ref().map(|w| &w.1) {
                                Some(Ok(i)) => {
                                    let lim = boardsim::MIC_MAXN as f64 / i.rate as f64;
                                    let cut = if sim.engine == boardsim::Engine::Verilator && i.frames > boardsim::MIC_MAXN { format!("\nVerilator reads its first {lim:.1} s only") } else { String::new() };
                                    format!("{}\n{}{cut}", f.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()), i.text())
                                }
                                Some(Err(e)) => e.clone(),
                                None => String::new(),
                            };
                            ui.add(egui::Label::new(RichText::new(txt).small().color(p.dim)).wrap());
                        }
                    }
                    _ => {
                        if before != 2 && !matches!(sim.timeline.mic, Mic::Synth { .. }) { sim.timeline.mic = Mic::tone(boardsim::MIC_DEFAULT_HZ, boardsim::MIC_DEFAULT_LEVEL); }
                        if let Mic::Synth { square, level, .. } = &mut sim.timeline.mic {
                            ui.horizontal(|ui| {
                                ui.selectable_value(square, false, "Sine");
                                ui.selectable_value(square, true, "Square");
                                let mut pc = *level * 100.0;
                                if ui.add(egui::DragValue::new(&mut pc).range(0.0..=100.0).speed(1.0).suffix(" %")).on_hover_text("The level, % of full scale").changed() { *level = pc / 100.0; }
                            });
                        }
                        // the frequency: a slider on a log scale and a number; it holds the frequency from the cursor (Live: the live end) on
                        let now = sim.timeline.mic_hz_at(ti).unwrap_or(boardsim::MIC_DEFAULT_HZ);
                        let mut hz = now;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().slider_width = 100.0;
                            let a = ui.add(egui::Slider::new(&mut hz, boardsim::MIC_HZ_MIN..=boardsim::MIC_HZ_MAX).logarithmic(true).show_value(false))
                                .on_hover_text("Drag to hold this frequency from the cursor time on (in Live: from the live end)");
                            let b = ui.add(egui::DragValue::new(&mut hz).range(boardsim::MIC_HZ_MIN..=boardsim::MIC_HZ_MAX).speed(10.0).fixed_decimals(0).suffix(" Hz"));
                            if (a.changed() || b.changed()) && (hz - now).abs() > 1e-9 { sim.timeline.mic_hold(ti, hz); }
                        });
                        let mut go = false;
                        ui.horizontal(|ui| {
                            go = ui.button("Ramp to").on_hover_text("Sweep from the frequency at the cursor time (in Live: the live end) to this one over the time given").clicked();
                            ui.add(egui::DragValue::new(&mut side.ramp_hz).range(boardsim::MIC_HZ_MIN..=boardsim::MIC_HZ_MAX).speed(10.0).fixed_decimals(0).suffix(" Hz"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("in").small());
                            ui.add(egui::DragValue::new(&mut side.ramp_ms).range(0.001..=100_000.0).speed(0.1).suffix(" ms"));
                            ui.selectable_value(&mut side.ramp_log, false, "Lin").on_hover_text("Linear: the frequency changes by the same number of Hz each millisecond");
                            ui.selectable_value(&mut side.ramp_log, true, "Log").on_hover_text("Logarithmic: by the same ratio each millisecond (an audio sweep)");
                        });
                        if go { sim.timeline.mic_ramp(ti, side.ramp_hz, (side.ramp_ms * 1e6).round() as u64, side.ramp_log); }
                    }
                }
                ui.add(egui::Label::new(RichText::new(mic_text(&sim.timeline.mic)).small().color(p.dim)).wrap());
            }
            3 => {
                heading(ui, p, "Speaker (audio out)", ABOUT[3]);
                let has = side.sound(sim).is_some();
                let (txt, wave) = match &side.decoded {
                    Some((_, s, _, on)) if has => {
                        // the frequency in 5 ms around the cursor (a run may hold several sounds one after the other)
                        let c = (t as f64 * audio::RATE as f64 / 1e9) as usize;
                        let half = audio::RATE as usize / 400;
                        let (a, b) = (c.saturating_sub(half).min(s.len()), (c + half).min(s.len()));
                        side.cursor_hz = boardsim::tone_hz(&s[a..b], audio::RATE);
                        (format!("{}\nSpeaker on for {:.0} % of the run", match side.cursor_hz { Some(f) => format!("At the cursor: a tone of about {f:.0} Hz"), None => "At the cursor: no tone".to_string() }, on * 100.0), Some(s.clone()))
                    }
                    _ if sim.running() && sim.live() => ("No sound while Live is running. To hear the speaker: Stop, then Simulate, then Play sound.".to_string(), None),
                    _ if sim.shown_live => ("A live run keeps no sound. To hear the speaker: Simulate, then Play sound.".to_string(), None),
                    _ => ("No sound yet: Simulate, then Play sound.".to_string(), None),
                };
                if let Some(s) = &wave { waveform(ui, p, s, sim.replay.as_ref().map_or(1, |r| r.end_ns), t); }
                ui.add(egui::Label::new(RichText::new(txt).small().color(p.dim)).wrap());
                if wave.is_some() || side.play.is_some() { ui.horizontal(|ui| {
                    if side.play.is_some() {
                        if ui.button("Stop").clicked() { if let Some((_, s)) = &side.play { s.store(true, Ordering::Relaxed); } }
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    } else if ui.add_enabled(wave.is_some(), egui::Button::new("Play sound")).on_hover_text(format!("Play the run's sound on the PC's speakers at {:.0} % of full scale", PLAY_PEAK * 100.0)).clicked() {
                        if let Err(e) = side.play(sim) { side.status = e; }
                    }
                    ui.checkbox(&mut side.loop_1s, "Repeat to 1 s").on_hover_text("A run of a few milliseconds is too short to hear: play it over and over for about a second");
                }); }
            }
            4 => crate::ui_vga::small(ui, p, &mut side.vga, sim),
            5 => ps2_section(ui, p, sim, map, t),
            6 => sd_section(ui, p, sim, map, t),
            7 => xadc_section(ui, p, sim, side, map, t),
            8 => qspi_section(ui, p, sim, map, t),
            9 => eth_section(ui, p, sim, map, t),
            _ => {}
        }
    }
    // the pack's parts of the other sections (a section whose kind the pack does not declare is not listed)
    if sim.all_parts {
        for k in which.iter().filter(|k| !used(**k)) {
            if let Some(d) = map.parts.iter().find(|d| d.model == SECTION_KINDS[*k as usize]) { unused_section(ui, p, *k, &boardsim::parts::needs_text(map, d)); }
        }
    }
    moving
}

/// The lines of the PS/2 log: time, direction, the byte in hex and its meaning (`ps2::describe`, after the bytes before it in the same
/// direction).
pub fn ps2_log_lines(bytes: &[boardsim::ps2::Ps2Byte]) -> Vec<String> { ps2_log_lines_of(bytes, false) }
/// The same for the keyboard or the mouse (`ps2::mouse_words`, report 72).
pub fn ps2_log_lines_of(bytes: &[boardsim::ps2::Ps2Byte], mouse: bool) -> Vec<String> {
    let mw = if mouse { boardsim::ps2::mouse_words(bytes) } else { vec![] };
    let (to, from) = if mouse { ("FPGA->mouse", "mouse->FPGA") } else { ("FPGA->kbd", "kbd->FPGA") };
    let mut out = vec![];
    for (i, b) in bytes.iter().enumerate() {
        let d = if mouse { mw[i].clone() } else {
            let prev: Vec<u8> = bytes[..i].iter().filter(|x| x.from_host == b.from_host).map(|x| x.byte).collect();
            boardsim::ps2::describe(&prev[prev.len().saturating_sub(2)..], b.byte, b.from_host)
        };
        out.push(format!("{:>10} {} {:02X}{}{}", fmt_ns(b.t_ns), if b.from_host { to } else { from }, b.byte, if d.is_empty() { String::new() } else { format!("  {d}") }, if b.ok { "" } else { "  (bad frame)" }));
    }
    out
}

/// The USB keyboard or mouse (PS/2) section (report 62 section 4.5, report 72 section 4): the device (one switch), plugged in, the fast
/// clock, the bytes on the lines up to the cursor; the keyboard's lock LEDs, key packets and Type; the mouse's wheel option, pad and Move.
fn ps2_section(ui: &mut Ui, p: &Palette, sim: &mut Sim, map: &BoardMap, t: u64) {
    let mouse = sim.timeline.ps2_is_mouse_at(t);
    if mouse {
        heading_x(ui, p, "USB mouse (PS/2)", PS2_MOUSE_ABOUT, &ps2_notes(map, PS2_MOUSE_NOTE), None);
    } else {
        heading_x(ui, p, "USB keyboard (PS/2)", ABOUT[5], &ps2_notes(map, PS2_KBD_NOTE), None);
    }
    let mode = sim.timeline.ps2_mode_at(t);
    let at = sim.input_ns();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Device").small());
        let mut m = mouse;
        ui.selectable_value(&mut m, false, "Keyboard").on_hover_text("A PS/2 keyboard on the lines (the board's USB port with a keyboard)");
        ui.selectable_value(&mut m, true, "Mouse").on_hover_text("A PS/2 mouse on the lines (the board's USB port with a mouse); changing the device is unplugging one and plugging the other in, from the cursor time (in Live the live end) on");
        if m != mouse { sim.timeline.ps2_mouse(at, m); if !m { sim.mouse_bound = false; } }
    });
    let dev = if mouse { "mouse" } else { "keyboard" };
    let mut plugged = mode & 3 != 0;
    if ui.checkbox(&mut plugged, "Plugged in").on_hover_text(format!("Plug the {dev} in or out from the cursor time on; 1 ms after it is plugged in it sends AA (self-test passed){}", if mouse { " and 00 (its ID)" } else { "" })).changed() { sim.timeline.ps2_plug(t, plugged); }
    let mut fast = mode & 3 == 2;
    if ui.add_enabled(plugged, egui::Checkbox::new(&mut fast, "Fast PS/2 clock (not the board)")).on_hover_text(if mouse { "A 125 kHz clock (4 µs phases) instead of 12.5 kHz (40 µs), and the mouse's reports ten times as often: a tenth of the simulated time. The board's host does not do this; a design that checks the clock's timing may reject it." } else { "A 125 kHz clock (4 µs phases) instead of 12.5 kHz (40 µs): a key takes a tenth of the simulated time. The board's host does not do this; a design that checks the clock's timing may reject it." }).changed() { sim.timeline.ps2_fast(t, fast); }
    if mouse {
        let mut wheel = mode & 8 != 0;
        if ui.add_enabled(plugged, egui::Checkbox::new(&mut wheel, "Wheel (not the board)")).on_hover_text("The mouse answers the sample rates C8, 64, 50 in a row with the ID 03 and sends four-byte packets with the wheel. The board's PIC24 takes Boot-protocol HID devices, whose mouse report has no wheel (report 72; not checked on the board), so this is off by default.").changed() { sim.timeline.ps2_wheel(t, wheel); }
    }
    let bytes = sim.ps2_bytes().cloned().unwrap_or_default();
    let upto: Vec<boardsim::ps2::Ps2Byte> = bytes.iter().filter(|b| b.t_ns <= t).cloned().collect();
    if mouse {
        mouse_pad(ui, p, sim);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut sim.mouse_move_txt).desired_width(110.0).hint_text("dx,dy[,LRM][,dz]"));
            if ui.button("Move").on_hover_text("Move the mouse from the cursor time on (in Live at the live end): counts to the right and up, the buttons held (L, R, M), and the wheel; a move of more than 255 counts is sent in parts").clicked() {
                let txt = sim.mouse_move_txt.clone();
                sim.status = match sim.mouse_move(&txt) { Ok(end) => format!("Mouse move {txt} until {}: recorded in the timeline", fmt_ns(end)), Err(e) => format!("Move {txt}: {e}") };
            }
        });
        let n = sim.timeline.ps2.iter().filter(|e| matches!(e.1, boardsim::Ps2Ev::Move { .. })).count();
        let after = sim.timeline.ps2.iter().filter(|e| matches!(e.1, boardsim::Ps2Ev::Move { .. }) && e.0 > t).count();
        ui.label(RichText::new(format!("{n} move(s) in the inputs, {after} after the cursor")).small().color(p.dim));
    } else {
        // the lock LEDs the design set with ED
        let leds = boardsim::ps2::leds(&upto, t);
        ui.horizontal(|ui| {
            for (name, bit) in [("Num", 1u8), ("Caps", 2), ("Scroll", 0)] {
                let on = leds.map_or(false, |l| l >> bit & 1 == 1);
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, if on { Color32::from_rgb(80, 220, 90) } else { Color32::from_gray(70) });
                ui.label(RichText::new(name).small().color(if on { p.text } else { p.dim }));
            }
        }).response.on_hover_text(match leds { Some(l) => format!("The lock LEDs the design set (ED {l:02X}) up to the cursor"), None => "The design has not set the lock LEDs (no ED command) up to the cursor".into() });
        let pk = sim.timeline.ps2_packets();
        let after = pk.iter().filter(|x| x.0 > t).count();
        ui.label(RichText::new(format!("{} key packet(s) in the inputs, {after} after the cursor", pk.len())).small().color(p.dim));
    }
    // the log up to the cursor, the newest at the bottom
    let lines = ps2_log_lines_of(&upto, mouse);
    egui::ScrollArea::vertical().id_salt("ps2_log").max_height(110.0).stick_to_bottom(true).show(ui, |ui| {
        if lines.is_empty() { ui.label(RichText::new(if sim.replay.is_some() { "No byte on the lines up to the cursor." } else { "Simulate to see the bytes on the lines." }).small().color(p.dim)); }
        for l in &lines { ui.add(egui::Label::new(RichText::new(l).monospace().small()).truncate()).on_hover_text(l); }
    });
    if mouse {
        return;
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut sim.ps2_type_txt).desired_width(110.0).hint_text("text to type"));
        if ui.button("Type").on_hover_text("Type the text on the keyboard from the cursor time on (in Live at the live end): each character's make and break codes, with Shift for capitals and symbols; \\n is Enter").clicked() {
            let txt = sim.ps2_type_txt.clone();
            sim.status = match sim.ps2_type(&txt) { Ok(end) => format!("Typed \"{txt}\" on the PS/2 keyboard until {}: recorded in the timeline", fmt_ns(end)), Err(e) => e };
        }
    });
}

/// The mouse pad (report 72, M1 and M4): in a live run a click binds the PC mouse to the board's mouse (the pointer is hidden and held on the
/// pad; Esc releases it, as the pad says); outside Live it says so. The buttons last sent light up.
fn mouse_pad(ui: &mut Ui, p: &Palette, sim: &mut Sim) {
    let w = ui.available_width().min(260.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
    let bound = sim.mouse_bound;
    ui.painter().rect_filled(r, 6.0, if bound { Color32::from_rgb(30, 60, 40) } else { Color32::from_gray(40) });
    ui.painter().rect_stroke(r, 6.0, egui::Stroke::new(1.0, if bound { Color32::from_rgb(80, 220, 90) } else { Color32::from_gray(90) }), egui::StrokeKind::Inside);
    let text = if bound { "The PC mouse is the board's mouse\nEsc releases it" } else if sim.live() { "Click to use the PC mouse here\n(Esc releases it)" } else { "Mouse pad: works in a Live run\n(use Move outside Live)" };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), if bound { p.text } else { p.dim });
    let held = sim.timeline.ps2_buttons_at(sim.input_ns());
    for (k, name) in ["L", "M", "R"].iter().enumerate() {
        let bit = [1u8, 4, 2][k];
        let c = egui::pos2(r.right() - 46.0 + 16.0 * k as f32, r.top() + 10.0);
        ui.painter().circle_filled(c, 5.0, if held & bit != 0 { Color32::from_rgb(80, 220, 90) } else { Color32::from_gray(70) });
        ui.painter().text(c + vec2(0.0, 11.0), egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(9.0), p.dim);
    }
    if bound { sim.mouse_pad = Some(r.center()); }
    if resp.clicked() && !bound {
        if sim.live() { sim.mouse_bound = true; sim.mouse_pad = Some(r.center()); sim.status = "The PC mouse is the board's mouse: Esc releases it".into(); }
        else { sim.status = "The mouse pad works in a Live run; use Move to record a move at the cursor".into(); }
    }
}
/// The microSD card's log lines up to `t` as shown: the time (from ps) and the event.
pub fn sd_log_lines(log: &str, t: u64) -> Vec<String> {
    boardsim::sd_log_until(log, t).iter().map(|l| match l.split_once('\t') {
        Some((ps, rest)) => format!("{:>10} {}", ps.parse::<u64>().map_or(ps.to_string(), |x| fmt_ns(x / 1000)), rest.replace('\t', " ")),
        None => l.clone(),
    }).collect()
}

/// The microSD card section (report 65 section 3.7): the source (the project's default, a folder, an image, a blank card or none), the type,
/// Inserted (recorded at the cursor, in Live at the live end), the card's log up to the cursor, Save card image and Open build folder.
fn sd_section(ui: &mut Ui, p: &Palette, sim: &mut Sim, map: &BoardMap, t: u64) {
    heading(ui, p, "microSD card", ABOUT[6]);
    for n in map.notes.iter().filter(|n| n.contains("SD_RESET") || n.contains("SD_CD")) { ui.add(egui::Label::new(RichText::new(n).small().color(p.dim)).wrap()); }
    let card = sim.timeline.sd.clone().unwrap_or_default();
    let kinds = ["Project default", "Folder", "Image", "Blank", "No card"];
    let cur = match &card.src { None => 0, Some(boardsim::SdSrc::Folder(_)) => 1, Some(boardsim::SdSrc::Image(_)) => 2, Some(boardsim::SdSrc::Blank(_)) => 3, Some(boardsim::SdSrc::None) => 4 };
    let mut k = cur;
    egui::ComboBox::from_id_salt("sd_src").width(130.0).selected_text(kinds[cur]).show_ui(ui, |ui| { for (i, n) in kinds.iter().enumerate() { ui.selectable_value(&mut k, i, *n); } });
    if k != cur {
        match k {
            0 => sim.timeline.sd_card().src = None,
            3 => sim.timeline.sd_card().src = Some(boardsim::SdSrc::Blank(sim.sd_blank_mib.clamp(1, 2047) as u64 * 1024 * 1024)),
            4 => sim.timeline.sd_card().src = Some(boardsim::SdSrc::None),
            _ => sim.sd_path_txt.clear(),
        }
    }
    match (k, &card.src) {
        (1 | 2, src) => {
            if let Some(boardsim::SdSrc::Folder(x) | boardsim::SdSrc::Image(x)) = src { if sim.sd_path_txt.is_empty() { sim.sd_path_txt = x.display().to_string(); } }
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut sim.sd_path_txt).desired_width(120.0).hint_text(if k == 1 { "folder" } else { "image file (.img)" }));
                let mut apply = r.lost_focus() && !sim.sd_path_txt.trim().is_empty();
                if ui.button("Browse...").clicked() {
                    let d = crate::dlgutil::FileDialog::new().set_directory(&sim.proj_dir);
                    let pick = if k == 1 { d.pick_folder() } else { d.add_filter("Card image", &["img", "bin"]).pick_file() };
                    if let Some(x) = pick { sim.sd_path_txt = x.display().to_string(); apply = true; }
                }
                if apply { let v = sim.sd_path_txt.clone(); sim.status = sim.set_sd_text(&v).unwrap_or_else(|e| e); }
            });
        }
        (3, _) => {
            ui.horizontal(|ui| {
                if ui.add(egui::DragValue::new(&mut sim.sd_blank_mib).range(1..=2047).suffix(" MiB")).changed() { sim.timeline.sd_card().src = Some(boardsim::SdSrc::Blank(sim.sd_blank_mib as u64 * 1024 * 1024)); }
                ui.label(RichText::new("blocks read 00 until written").small().color(p.dim));
            });
        }
        _ => {}
    }
    ui.horizontal(|ui| {
        let mut hc = card.hc;
        ui.selectable_value(&mut hc, true, "SDHC").on_hover_text("Block addresses (CMD17 argument = block number), CSD 2.0");
        ui.selectable_value(&mut hc, false, "SDSC").on_hover_text("Byte addresses (block number x 512), CSD 1.0");
        if hc != card.hc { sim.timeline.sd_card().hc = hc; }
        let ti = sim.input_time();
        let mut ins = sim.timeline.sd_inserted_at(ti);
        if ui.add_enabled(cur != 4, egui::Checkbox::new(&mut ins, "Inserted")).on_hover_text("Put the card in or take it out from the cursor time on (in Live at the live end); a card put in starts again in SD mode").changed() {
            sim.timeline.sd_insert(ti, ins);
            sim.status = format!("microSD card {} at {}: recorded in the timeline{}", if ins { "inserted" } else { "removed" }, fmt_ns(ti), if sim.live() { "" } else { " (Simulate to see it)" });
        }
    });
    if let Some(sd) = sim.last.as_ref().and_then(|r| r.sd.as_ref()) { ui.add(egui::Label::new(RichText::new(format!("Last run: {}", sd.text)).small().color(p.dim)).wrap()); }
    let lines = sim.sd_log_text().map(|l| sd_log_lines(l, t)).unwrap_or_default();
    egui::ScrollArea::vertical().id_salt("sd_log").max_height(110.0).stick_to_bottom(true).show(ui, |ui| {
        if lines.is_empty() { ui.label(RichText::new(if sim.replay.is_some() { "No card event up to the cursor." } else { "Simulate to see the card's commands." }).small().color(p.dim)); }
        for l in &lines { ui.add(egui::Label::new(RichText::new(l).monospace().small()).truncate()).on_hover_text(l); }
    });
    ui.horizontal(|ui| {
        if ui.add_enabled(sim.sd_build.is_some(), egui::Button::new("Save card image...")).on_hover_text("The card's source with the blocks the design wrote, as an image file (in Live up to the last block written)").clicked() {
            if let Some(out) = crate::dlgutil::FileDialog::new().add_filter("Card image", &["img"]).set_file_name("card.img").save_file() { sim.status = sim.sd_save(&out); }
        }
        if ui.add_enabled(sim.sd_build.is_some(), egui::Button::new("Open build folder")).on_hover_text("The card's log, journal and folder image are in the project's build folder").clicked() {
            if let Some(b) = &sim.sd_build { let _ = std::process::Command::new("explorer.exe").arg(b).spawn(); }
        }
    });
}

/// The hex view's lines: 16 bytes each, the address, the bytes, the printable characters.
pub fn hex_lines(addr: u32, bytes: &[u8]) -> Vec<String> {
    bytes.chunks(16).enumerate().map(|(i, c)| {
        let hex: Vec<String> = c.iter().map(|b| format!("{b:02X}")).collect();
        let txt: String = c.iter().map(|b| if (0x20..0x7F).contains(b) { *b as char } else { '.' }).collect();
        format!("{:06X}  {}  {txt}", (addr as usize + i * 16) % boardsim::qspi::SIZE, hex.join(" "))
    }).collect()
}

/// The Quad-SPI flash section (report 67 section 3.6): the settings (source, chip, timing, the registers for the next Reset, Reset flash),
/// the flash as at the cursor (registers, 64 bytes at an address), its log up to the cursor, Save flash image and Open build folder.
fn qspi_section(ui: &mut Ui, p: &Palette, sim: &mut Sim, map: &BoardMap, t: u64) {
    use boardsim::qspi::{Chip, FlashSrc, Timing};
    heading(ui, p, "Quad-SPI flash", ABOUT[8]);
    let cfg = sim.timeline.qspi.clone().unwrap_or_default();
    let state = (!sim.proj_dir.as_os_str().is_empty()).then(|| boardsim::qspi::state_regs(&sim.proj_dir)).flatten();
    // the source
    let kinds = ["Blank", "Files at offsets", "Project bitstream"];
    let cur = match cfg.src { FlashSrc::Blank => 0, FlashSrc::Files(_) => 1, FlashSrc::Bitstream => 2 };
    let mut k = cur;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Source").small());
        egui::ComboBox::from_id_salt("qspi_src").width(130.0).selected_text(kinds[cur]).show_ui(ui, |ui| { for (i, n) in kinds.iter().enumerate() { ui.selectable_value(&mut k, i, *n); } })
            .response.on_hover_text("What Reset flash (and the first run) writes into the project's flash state: all FFh, files at offsets, or the configuration data of the project's bitstream (build/<top>.bit after its header) at 0");
    });
    if k != cur { sim.flash_cfg().src = match k { 1 => FlashSrc::Files(vec![]), 2 => FlashSrc::Bitstream, _ => FlashSrc::Blank }; }
    if let FlashSrc::Files(files) = &cfg.src {
        let mut drop = None;
        for (i, (off, f)) in files.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{off:06X}h  {}", f.file_name().map_or(f.display().to_string(), |n| n.to_string_lossy().to_string()))).monospace().small()).on_hover_text(f.display().to_string());
                if ui.small_button("x").on_hover_text("Remove this file from the source").clicked() { drop = Some(i); }
            });
        }
        if let Some(i) = drop { if let FlashSrc::Files(v) = &mut sim.flash_cfg().src { v.remove(i); } }
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut sim.qspi_file_txt).desired_width(120.0).hint_text("0x400000=file.bin"));
            let mut add = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !sim.qspi_file_txt.trim().is_empty();
            if ui.button("Browse...").on_hover_text("Choose a file; it goes at the offset written before `=` (0 if none)").clicked() {
                if let Some(x) = crate::dlgutil::FileDialog::new().set_directory(&sim.proj_dir).pick_file() {
                    let off = sim.qspi_file_txt.split_once('=').map_or("0".to_string(), |x| x.0.trim().to_string());
                    sim.qspi_file_txt = format!("{}={}", if off.is_empty() { "0" } else { &off }, x.display());
                    add = true;
                }
            }
            if add { let v = sim.qspi_file_txt.clone(); sim.status = sim.qspi_add_file(&v).unwrap_or_else(|e| e); }
        });
    }
    // the chip: the state belongs to one chip; another needs Reset flash
    ui.horizontal(|ui| {
        let mut chip = cfg.chip;
        ui.selectable_value(&mut chip, Chip::Fl128s, "S25FL128S").on_hover_text("The default: 64 KB sectors with 32 x 4 KB parameter sectors (hybrid)");
        ui.selectable_value(&mut chip, Chip::Fl127s, "S25FL127S").on_hover_text("The other chip Digilent fitted; its own latency codes, IDs, SR2 and times");
        if chip != cfg.chip { sim.flash_cfg().chip = chip; }
    });
    if let Some(s) = state.filter(|s| s.chip != cfg.chip) {
        ui.add(egui::Label::new(RichText::new(format!("The project's flash state belongs to the {}: Reset flash to use the {} (the run refuses otherwise).", s.chip.part(), cfg.chip.part())).small().color(p.warn)).wrap());
    }
    ui.horizontal(|ui| {
        let mut tm = cfg.timing;
        ui.selectable_value(&mut tm, Timing::Scaled, "Scaled times").on_hover_text("Program and erase take the datasheet's typical time / 100 (a page 2.5 µs, a 64 KB sector 1.3 ms on the 128S)");
        ui.selectable_value(&mut tm, Timing::Datasheet, "Datasheet times").on_hover_text("The datasheet's typical times (a page 250 µs, a 64 KB sector 130 ms): long runs");
        if tm != cfg.timing { sim.flash_cfg().timing = tm; }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("At Reset: SR1").small());
        let mut s1 = format!("{:02X}", cfg.sr1);
        if ui.add(egui::TextEdit::singleline(&mut s1).desired_width(40.0).font(egui::TextStyle::Monospace)).on_hover_text("SR1 after Reset flash (SRWD and BP2-0 are kept)").changed() { if let Some(v) = boardsim::qspi::parse_reg(&s1) { sim.flash_cfg().sr1 = v; } }
        ui.label(RichText::new("CR1").small());
        let mut c1 = format!("{:02X}", cfg.cr1);
        if ui.add(egui::TextEdit::singleline(&mut c1).desired_width(40.0).font(egui::TextStyle::Monospace)).on_hover_text("CR1 after Reset flash (02h: QUAD on). Whether Digilent's flashes leave the factory with QUAD = 1: not verified").changed() { if let Some(v) = boardsim::qspi::parse_reg(&c1) { sim.flash_cfg().cr1 = v; } }
        if ui.button("Reset flash").on_hover_text("Make the project's flash state again from the source, the chip and these registers (what the design wrote is lost)").clicked() {
            let top = map.top.clone();
            sim.status = sim.qspi_reset(&top);
        }
    });
    if let Some(q) = sim.last.as_ref().and_then(|r| r.qspi.as_ref()) { ui.add(egui::Label::new(RichText::new(format!("Last run: {}", q.text)).small().color(p.dim)).wrap()); }
    // as at the cursor: the registers and 64 bytes
    let view = sim.qspi_at_cursor();
    ui.horizontal(|ui| {
        ui.label(RichText::new("At the cursor").small().strong());
        let r = ui.add(egui::TextEdit::singleline(&mut sim.qspi_addr_txt).desired_width(72.0).font(egui::TextStyle::Monospace)).on_hover_text("The address of the hex view (hex)");
        if r.changed() { if let Ok(a) = u32::from_str_radix(sim.qspi_addr_txt.trim().trim_end_matches(['h', 'H']), 16) { sim.qspi_addr = a & 0xFF_FFFF; } }
        for (lbl, d) in [("-", -64i64), ("+", 64)] {
            if ui.small_button(lbl).on_hover_text("64 bytes back or on").clicked() { sim.qspi_addr = (sim.qspi_addr as i64 + d).rem_euclid(boardsim::qspi::SIZE as i64) as u32; sim.qspi_addr_txt = format!("{:06X}", sim.qspi_addr); }
        }
    });
    match &view {
        Some((bytes, regs)) => {
            let rt = match regs {
                Some((s1, c1, s2, bar)) => format!("SR1 {s1:02X}h  CR1 {c1:02X}h  SR2 {s2:02X}h  BAR {bar:02X}h\nWIP {}  WEL {}  QUAD {}  BP {}", s1 & 1, s1 >> 1 & 1, c1 >> 1 & 1, s1 >> 2 & 7),
                None => "registers: none written up to the cursor".into(),
            };
            ui.label(RichText::new(rt).monospace().small().color(p.dim));
            for l in hex_lines(sim.qspi_addr, bytes) { ui.add(egui::Label::new(RichText::new(l).monospace().small()).truncate()); }
        }
        None => { ui.label(RichText::new("Simulate to see the flash as at the cursor.").small().color(p.dim)); }
    }
    let lines = sim.qspi_log_text().map(|l| sd_log_lines(l, t)).unwrap_or_default();
    egui::ScrollArea::vertical().id_salt("qspi_log").max_height(110.0).stick_to_bottom(true).show(ui, |ui| {
        if lines.is_empty() { ui.label(RichText::new(if sim.replay.is_some() { "No flash event up to the cursor." } else { "Simulate to see the flash's commands." }).small().color(p.dim)); }
        for l in &lines { ui.add(egui::Label::new(RichText::new(l).monospace().small()).truncate()).on_hover_text(l); }
    });
    ui.horizontal(|ui| {
        if ui.add_enabled(sim.qspi_build.is_some(), egui::Button::new("Save flash image...")).on_hover_text("The 16 MiB of the flash as at the cursor (the run's start with the design's programs and erases up to the cursor)").clicked() {
            if let Some(out) = crate::dlgutil::FileDialog::new().add_filter("Flash image", &["bin"]).set_file_name("flash.bin").save_file() { sim.status = sim.qspi_save(&out, false); }
        }
        if ui.add_enabled(sim.qspi_build.is_some(), egui::Button::new("Open build folder")).on_hover_text("The flash's log, journal and the run's base image are in the project's build folder").clicked() {
            if let Some(b) = &sim.qspi_build { let _ = std::process::Command::new("explorer.exe").arg(b).spawn(); }
        }
    });
}

/// The kinds of the Ethernet send builder: (the `--eth-send` kind, the name in the menu, what its field takes).
pub const ETH_KINDS: [(&str, &str, &str); 5] = [("ping", "Ping", "count,every (e.g. 3,1ms; empty: one)"), ("arp", "ARP request", "no arguments"),
    ("udp", "UDP", "port,data (e.g. 7,hello or 7,hex:0102)"), ("raw", "Raw bytes", "hex, from the destination MAC to the end of the payload"), ("pcap", "pcap file", "the file (Browse...)")];

/// The Ethernet frame list (report 68 section 3.10): the journal's frames that start up to `t_ps`, as (index, line): time, direction, type,
/// source -> destination, summary, length, Rust's checks (FCS, runt, oversize, gap) and the flags.
pub fn eth_frame_lines(fs: &[boardsim::eth::JFrame], t_ps: u64) -> Vec<(usize, String)> {
    let chk = boardsim::eth::checks(fs);
    fs.iter().enumerate().filter(|(_, f)| f.t0 <= t_ps).map(|(i, f)| {
        let (sd, ty, sum) = boardsim::eth::summary(&f.bytes);
        let mut notes = chk[i].clone();
        if notes.is_empty() && f.flags & (boardsim::eth::F_NOSFD | boardsim::eth::F_PARTIAL) == 0 { notes.push("FCS right".into()); }
        let fl = f.flags_text();
        if !fl.is_empty() { notes.push(fl); }
        (i, format!("{:>10} {:<12} {ty} {sd}  {sum}  {} B  [{}]", fmt_ns(f.t0 / 1000), f.dir_text(), f.bytes.len(), notes.join("; ")))
    }).collect()
}

/// A hex dump, 16 bytes a line with the offset.
pub fn eth_hex_lines(b: &[u8]) -> Vec<String> {
    b.chunks(16).enumerate().map(|(i, c)| format!("{:04X}  {}", i * 16, c.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" "))).collect()
}

/// The PHY as at the cursor, in words (from its log): the link, the lines, the LEDs and the registers' last values.
pub fn eth_state_text(s: &boardsim::eth::PhyState) -> String {
    let link = if s.in_reset { "in reset (ETH_RSTN low)".to_string() } else { s.link.as_ref().map_or("down".to_string(), |m| format!("up, {m}")) };
    let mut flags = vec![format!("cable {}", if s.cable { "in" } else { "out" }), format!("energy {}", if s.energy { "on" } else { "off" }), format!("nINT {}", if s.nint { "low" } else { "high" })];
    if s.isolate { flags.push("isolated".into()); }
    if s.power_down { flags.push("powered down".into()); }
    if s.loopback { flags.push("loopback".into()); }
    let regs: Vec<String> = s.regs.iter().map(|(r, v)| format!("{r:02X}h={v:04X}h")).collect();
    format!("Link {link}; {}\nLD24 {}, LD23 {}\nRegisters (last read or written): {}", flags.join(", "), if s.ld24 { "on" } else { "off" }, if s.ld23 { "on" } else { "off" },
            if regs.is_empty() { "none".to_string() } else { regs.join(" ") })
}

/// The Ethernet section (report 68 section 3.10): the settings (cable, partner, timing, replies, the PC's and the board's addresses), the
/// send builder (frames from the PC at the input time), the PHY at the cursor, the frames up to the cursor with a decoded header tree and a
/// hex dump of the selected one, Save capture and Open build folder.
fn eth_section(ui: &mut Ui, p: &Palette, sim: &mut Sim, _map: &BoardMap, t: u64) {
    use boardsim::eth::{self, Partner, Timing};
    heading(ui, p, "Ethernet", ABOUT[9]);
    let cfg = sim.timeline.eth.clone().unwrap_or_default();
    let ti = sim.input_time();
    // the settings
    ui.horizontal(|ui| {
        let mut on = cfg.cable_at(ti);
        if ui.checkbox(&mut on, "Cable in").on_hover_text("Plug the cable in or out at the cursor time (in Live at the live end)").changed() {
            sim.eth_cfg().set_cable(ti, on);
            sim.status = format!("Ethernet: cable {} at {}", if on { "in" } else { "out" }, fmt_ns(ti));
        }
        let mut pt = cfg.partner;
        egui::ComboBox::from_id_salt("eth_partner").width(64.0).selected_text(pt.name()).show_ui(ui, |ui| { for x in Partner::ALL { ui.selectable_value(&mut pt, x, x.name()); } })
            .response.on_hover_text("What the PC's network card can do (it advertises this mode and the lower ones, and always auto-negotiates)");
        if pt != cfg.partner { sim.eth_cfg().partner = pt; }
    });
    ui.horizontal(|ui| {
        let mut tm = cfg.timing;
        ui.selectable_value(&mut tm, Timing::Scaled, "Scaled times").on_hover_text("Link-up 20 µs, soft reset 5 µs, energy timeout 25.6 µs: short runs");
        ui.selectable_value(&mut tm, Timing::Realistic, "Realistic").on_hover_text("Link-up 1.5 s, soft reset 0.5 s, energy timeout 256 ms: very long runs");
        if tm != cfg.timing { sim.eth_cfg().timing = tm; }
        let mut rep = cfg.replies;
        if ui.checkbox(&mut rep, "Replies").on_hover_text("The PC answers ARP requests for its address, pings (ICMP echo) and UDP to port 7").changed() { sim.eth_cfg().replies = rep; }
    });
    if cfg.timing == Timing::Realistic {
        ui.add(egui::Label::new(RichText::new("Realistic times: the link comes up 1.5 s after reset, about 25 min of wall time in Icarus and about 3 min with Verilator.").small().color(p.warn)).wrap());
    }
    egui::CollapsingHeader::new(RichText::new(format!("Addresses: PC {}, board {}", eth::ip_text(&cfg.pc_ip), eth::ip_text(&cfg.board_ip))).small()).id_salt("eth_addr").show(ui, |ui| for (lbl, pc) in [("PC", true), ("Board", false)] {
        ui.horizontal(|ui| {
            ui.label(RichText::new(lbl).small());
            let cur = if pc { format!("{},{}", eth::mac_text(&cfg.pc_mac), eth::ip_text(&cfg.pc_ip)) } else { format!("{},{}", eth::mac_text(&cfg.board_mac), eth::ip_text(&cfg.board_ip)) };
            let txt = if pc { &mut sim.eth_pc_txt } else { &mut sim.eth_board_txt };
            if txt.is_empty() { *txt = cur.clone(); }
            let r = ui.add(egui::TextEdit::singleline(txt).desired_width(ui.available_width().max(120.0)).font(egui::TextStyle::Monospace))
                .on_hover_text(if pc { "The PC's MAC and IPv4 address (<mac>,<ip>); Enter to set" } else { "The board's MAC and IPv4 address, used to build the PC's frames (<mac>,<ip>); Enter to set" });
            if r.lost_focus() {
                let v = txt.clone();
                match eth::parse_addr(&v) {
                    Ok((m, i)) => { let c = sim.eth_cfg(); if pc { c.pc_mac = m; c.pc_ip = i; } else { c.board_mac = m; c.board_ip = i; } }
                    Err(e) => { sim.status = format!("Ethernet: {e}"); if pc { sim.eth_pc_txt = cur; } else { sim.eth_board_txt = cur; } }
                }
            }
        });
    });
    // the send builder
    let k = sim.eth_kind.min(ETH_KINDS.len() - 1);
    ui.horizontal(|ui| {
        let mut nk = k;
        egui::ComboBox::from_id_salt("eth_kind").width(90.0).selected_text(ETH_KINDS[k].1).show_ui(ui, |ui| { for (i, x) in ETH_KINDS.iter().enumerate() { ui.selectable_value(&mut nk, i, x.1); } });
        if nk != k { sim.eth_kind = nk; sim.eth_args.clear(); }
        if ETH_KINDS[k].0 != "arp" {
            ui.add(egui::TextEdit::singleline(&mut sim.eth_args).desired_width(110.0).hint_text(ETH_KINDS[k].2)).on_hover_text(ETH_KINDS[k].2);
        }
        if ETH_KINDS[k].0 == "pcap" && ui.button("Browse...").clicked() {
            if let Some(x) = crate::dlgutil::FileDialog::new().add_filter("Capture", &["pcap"]).set_directory(&sim.proj_dir).pick_file() { sim.eth_args = x.display().to_string(); }
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut sim.eth_badfcs, "Bad FCS").on_hover_text("Send the frame with its FCS inverted");
        ui.label(RichText::new("RXER at byte").small());
        ui.add(egui::TextEdit::singleline(&mut sim.eth_rxer_txt).desired_width(36.0)).on_hover_text("A receive error (RXER high, RXD 01) from this byte to the end; empty: none");
        if ui.button("Send").on_hover_text("The PC sends the frame at the cursor time (in Live at the live end)").clicked() {
            let mut s = ETH_KINDS[k].0.to_string();
            if ETH_KINDS[k].0 != "arp" && !sim.eth_args.trim().is_empty() { s.push(','); s.push_str(sim.eth_args.trim()); }
            if ETH_KINDS[k].0 != "pcap" {
                if sim.eth_badfcs { s.push_str(",badfcs"); }
                if !sim.eth_rxer_txt.trim().is_empty() { s.push_str(&format!(",rxer={}", sim.eth_rxer_txt.trim())); }
            }
            sim.status = sim.eth_send(ti, &s);
        }
    });
    // the host bridge (report 73)
    ui.horizontal(|ui| {
        let live = sim.live();
        ui.add_enabled(!live, egui::Checkbox::new(&mut sim.eth_bridge_on, "Bridge to 127.0.0.2"))
            .on_hover_text("In Live: UDP datagrams that programs on this PC send to 127.0.0.2:<port> enter the board as frames from the virtual PC (at the live end); the design's UDP replies to them go back. UDP only. Ping stays with Send: Windows answers ping on 127.0.0.2 itself. The simulation is slower than real time, so a program that waits for a reply may time out.");
        ui.label(RichText::new("ports").small());
        ui.add_enabled(!live, egui::TextEdit::singleline(&mut sim.eth_bridge_ports).desired_width(80.0).hint_text("5000"))
            .on_hover_text("Comma list of UDP ports; saved in the project (board_eth_bridge_ports) when Live starts");
    });
    if let Some(b) = &sim.eth_bridge {
        let ports = b.ports().iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
        let on = if ports.is_empty() { "no port open".to_string() } else { format!("127.0.0.2:{ports}") };
        ui.label(RichText::new(format!("Bridge: {on}; {} datagram(s) in, {} out", b.n_in, b.n_out)).small());
        if let Some(n) = b.notes.last() { ui.add(egui::Label::new(RichText::new(n).small().color(p.warn)).wrap()); }
    }
    let n = cfg.frames.len();
    let next: Vec<String> = cfg.frames.iter().filter(|f| f.t_ns >= t).take(2).map(|f| format!("{} {}", fmt_ns(f.t_ns), f.what)).collect();
    ui.add(egui::Label::new(RichText::new(format!("{n} frame(s) from the PC in the timeline{}", if next.is_empty() { String::new() } else { format!("; next: {}", next.join(", ")) })).small().color(p.dim)).wrap());
    // the PHY at the cursor
    ui.label(RichText::new("PHY at the cursor").small().strong());
    match sim.eth_state() {
        Some(s) => { ui.add(egui::Label::new(RichText::new(eth_state_text(&s)).monospace().small().color(p.dim)).wrap()); }
        None => { ui.label(RichText::new("Simulate to see the PHY's state.").small().color(p.dim)); }
    }
    // the frames up to the cursor
    let fs = sim.eth_frames().cloned().unwrap_or_default();
    let lines = eth_frame_lines(&fs, t.saturating_mul(1000));
    ui.label(RichText::new(format!("Frames up to the cursor: {}", lines.len())).small().strong());
    egui::ScrollArea::vertical().id_salt("eth_frames").max_height(110.0).stick_to_bottom(true).show(ui, |ui| {
        if lines.is_empty() { ui.label(RichText::new(if sim.replay.is_some() { "No frame up to the cursor." } else { "Simulate to see the frames." }).small().color(p.dim)); }
        for (i, l) in &lines {
            if ui.add(egui::Button::selectable(sim.eth_sel == Some(*i), RichText::new(l).monospace().small()).truncate()).on_hover_text(l).clicked() { sim.eth_sel = Some(*i); }
        }
    });
    if let Some(f) = sim.eth_sel.and_then(|i| fs.get(i)) {
        egui::ScrollArea::vertical().id_salt("eth_decode").max_height(150.0).show(ui, |ui| {
            for (d, l) in eth::decode(&f.bytes) { ui.label(RichText::new(format!("{}{l}", "  ".repeat(d as usize))).monospace().small()); }
            for l in eth_hex_lines(&f.bytes) { ui.add(egui::Label::new(RichText::new(l).monospace().small().color(p.dim)).truncate()); }
        });
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(sim.eth_build.is_some(), egui::Button::new("Save capture...")).on_hover_text("The frames up to the cursor as a pcap file (nanosecond times, the FCS kept), for Wireshark or a later Send of a pcap file").clicked() {
            if let Some(out) = crate::dlgutil::FileDialog::new().add_filter("Capture", &["pcap"]).set_file_name("board.pcap").save_file() { sim.status = sim.eth_save(&out); }
        }
        if ui.add_enabled(sim.eth_build.is_some(), egui::Button::new("Open build folder")).on_hover_text("The PHY's log, its frame journal and the RX file of the PC's frames are in the project's build folder").clicked() {
            if let Some(b) = &sim.eth_build { let _ = std::process::Command::new("explorer.exe").arg(b).spawn(); }
        }
    });
}

/// The name of an XADC register (UG480 chapter 3 and Table 4-8), for the DRP list.
pub fn xadc_reg_name(a: u8) -> String {
    let s = match a {
        0x00 => "Temperature", 0x01 => "VCCINT", 0x02 => "VCCAUX", 0x03 => "VP/VN", 0x04 => "VREFP", 0x05 => "VREFN", 0x06 => "VCCBRAM",
        0x08 => "Supply offset", 0x09 => "ADC offset", 0x0A => "ADC gain", 0x10..=0x1F => return format!("VAUX{}", a - 0x10),
        0x20 => "Max temperature", 0x21 => "Max VCCINT", 0x22 => "Max VCCAUX", 0x23 => "Max VCCBRAM",
        0x24 => "Min temperature", 0x25 => "Min VCCINT", 0x26 => "Min VCCAUX", 0x27 => "Min VCCBRAM", 0x3F => "Flags",
        0x40 => "Config 0", 0x41 => "Config 1", 0x42 => "Config 2", 0x48 => "Seq channels 0", 0x49 => "Seq channels 1", 0x4A => "Seq average 0",
        0x4B => "Seq average 1", 0x4C => "Seq bipolar 0", 0x4D => "Seq bipolar 1", 0x4E => "Seq settling 0", 0x4F => "Seq settling 1",
        0x50 => "Temp upper", 0x51 => "VCCINT upper", 0x52 => "VCCAUX upper", 0x53 => "OT limit", 0x54 => "Temp lower", 0x55 => "VCCINT lower",
        0x56 => "VCCAUX lower", 0x57 => "OT reset", 0x58 => "VCCBRAM upper", 0x5C => "VCCBRAM lower",
        _ => "",
    };
    s.to_string()
}

/// The value of an XADC register's code in units (the ideal transfer functions of report 66 section 3.2): degrees C for the temperature
/// registers, volts for the supplies (3 V full scale) and the analog inputs (1 V full scale; two's complement when `bip`); `None` for the
/// other registers. A temperature or supply result of 0000h is the value before the first conversion of that channel.
pub fn xadc_units(a: u8, code: u16, bip: bool) -> Option<String> {
    let c = code as f64;
    if code == 0 && matches!(a, 0x00..=0x02 | 0x06) { return Some("no result yet".into()); }
    match a {
        0x00 | 0x20 | 0x24 | 0x50 | 0x53 | 0x54 | 0x57 => Some(format!("{:.1} °C", c * 503.975 / 65536.0 - 273.15)),
        0x01 | 0x02 | 0x04..=0x06 | 0x21..=0x23 | 0x25..=0x27 | 0x51 | 0x52 | 0x55 | 0x56 | 0x58 | 0x5C => Some(format!("{:.3} V", c * 3.0 / 65536.0)),
        0x03 | 0x10..=0x1F => Some(format!("{:.3} V", if bip { code as i16 as f64 } else { c } / 65536.0)),
        _ => None,
    }
}

/// The DRP list of the XADC section (report 66 section 3.6): the log's accesses and warnings up to `t_ns`, newest first, at most `max`. A
/// result read from VP/VN or a VAUX channel is shown bipolar as the configuration says at that time (40h BU in single-channel mode, else
/// the channel's 4Ch/4Dh bit; never in default mode), from the log's `init` line and the writes before it.
pub fn xadc_log_lines(log: &str, t_ns: u64, max: usize) -> Vec<String> {
    let mut x = XadcRows::default();
    x.feed(log);
    x.flush();
    x.lines_at(t_ns, max)
}

/// The DRP list's rows as parsed so far from the XADC's log. They are kept between frames, and only the text added to the log since the
/// last frame is read and parsed. A live run keeps adding to the log, and parsing all of it at every frame took 29 ms a frame after a
/// minute of the Logo breaker (report 69 section 5).
pub struct XadcRows {
    path: std::path::PathBuf,
    /// bytes of the file read so far, and the last line when it has no line end yet (the model is still writing it)
    read: u64,
    part: String,
    /// the configuration registers as the lines so far leave them (the `init` line and the writes)
    reg: [u16; 128],
    /// (time in ps, row), in the log's (time) order
    rows: Vec<(u64, XadcRow)>,
}
enum XadcRow { Drp { wr: bool, a: u8, v: u16, bip: bool }, Warn(String), Cut }
impl Default for XadcRows {
    fn default() -> Self { XadcRows { path: Default::default(), read: 0, part: String::new(), reg: [0; 128], rows: vec![] } }
}
impl XadcRows {
    /// Reads what the file `f` has gained since the last call (all of it after a change of file, or when it got shorter: a new run).
    pub fn update_from(&mut self, f: &std::path::Path) {
        use std::io::{Read, Seek, SeekFrom};
        let len = similera_core::fsx::metadata(f).map_or(0, |m| m.len());
        if self.path != f || len < self.read { *self = XadcRows { path: f.to_path_buf(), ..Default::default() }; }
        if len == self.read { return; }
        let Ok(mut h) = similera_core::fsx::File::open(f) else { return };
        if h.seek(SeekFrom::Start(self.read)).is_err() { return; }
        let mut buf = vec![];
        if h.take(len - self.read).read_to_end(&mut buf).is_err() { return; }
        self.read += buf.len() as u64;
        self.feed(&String::from_utf8_lossy(&buf));
    }
    /// Parses `text`, which continues the text fed before; a last line without a line end waits for the rest (or `flush`).
    fn feed(&mut self, text: &str) {
        let mut s = std::mem::take(&mut self.part);
        s.push_str(text);
        let done = s.rfind('\n').map_or(0, |i| i + 1);
        for l in s[..done].lines() { self.line(l); }
        self.part = s[done..].to_string();
    }
    fn flush(&mut self) { let l = std::mem::take(&mut self.part); if !l.is_empty() { self.line(&l); } }
    fn line(&mut self, l: &str) {
        let hex = |s: &str| u16::from_str_radix(s.trim_end_matches('h'), 16).ok();
        let Some((ps, rest)) = l.split_once('\t') else { return };
        let Ok(ps) = ps.parse::<u64>() else { return };
        let reg = &mut self.reg;
        let w: Vec<&str> = rest.split_whitespace().collect();
        let row = match w.as_slice() {
            ["init", kv @ ..] => { for p in kv.chunks(2) { if let [a, v] = p { if let (Some(a), Some(v)) = (hex(a), hex(v)) { reg[(a & 0x7F) as usize] = v; } } } return; }
            ["drp", rw, a, v] => {
                let (Some(a), Some(v)) = (hex(a), hex(v)) else { return };
                let a = (a & 0x7F) as u8;
                let wr = *rw == "wr";
                if wr && a >= 0x40 { reg[a as usize] = v; }
                let seq = reg[0x41] >> 12;
                let ch = if a == 0x03 { Some(3usize) } else if (0x10..=0x1F).contains(&a) { Some(a as usize) } else { None };
                let bip = match ch {
                    _ if seq == 0 || seq >= 12 => false,
                    Some(_) if seq == 3 => reg[0x40] >> 10 & 1 == 1,
                    Some(3) => reg[0x4C] >> 11 & 1 == 1,
                    Some(c) => reg[0x4D] >> (c - 16) & 1 == 1,
                    None => false,
                };
                XadcRow::Drp { wr, a, v, bip }
            }
            ["warn", ..] => XadcRow::Warn(rest[5..].to_string()),
            ["cut"] => XadcRow::Cut,
            _ => return,
        };
        self.rows.push((ps, row));
    }
    /// The rows up to `t_ns`, newest first, at most `max`, as the DRP list shows them.
    pub fn lines_at(&self, t_ns: u64, max: usize) -> Vec<String> {
        let end = self.rows.partition_point(|r| r.0 <= t_ns.saturating_mul(1000));
        self.rows[end.saturating_sub(max)..end].iter().rev().map(|(ps, r)| {
            let time = fmt_ns(ps / 1000);
            match r {
                XadcRow::Drp { wr, a, v, bip } => {
                    let units = xadc_units(*a, *v, *bip).map_or(String::new(), |u| format!("  {u}{}", if *bip { " (bipolar)" } else { "" }));
                    format!("{time:>10} {} {a:02X}h {:<15} {v:04X}h{units}", if *wr { "wr" } else { "rd" }, xadc_reg_name(*a))
                }
                XadcRow::Warn(m) => format!("{time:>10} warning: {m}"),
                XadcRow::Cut => format!("{time:>10} (the log stops here: 100 000 lines)"),
            }
        }).collect()
    }
}

/// The XADC section (report 66 section 3.6): a vertical slider per JXADC pair (VAUXP - VAUXN, volts) and one for the die temperature, the
/// wave editor of the chosen input (DC, sine, triangle or square: offset, amplitude, period), the fixed supplies and the DRP list up to the
/// cursor. Settings are recorded at the cursor (in Live at the live end), like the temperature slider.
fn xadc_section(ui: &mut Ui, p: &Palette, sim: &mut Sim, side: &mut Side, map: &BoardMap, t: u64) {
    let mut extra = vec![XADC_SUPPLIES.to_string()];
    extra.extend(map.notes.iter().filter(|n| n.contains("XADC")).cloned());
    heading_x(ui, p, "XADC (analog)", ABOUT[7], &extra, None);
    let ti = sim.input_time();
    let mut chans: Vec<(u8, String, String)> = boardsim::parts::xadc_pairs(map).into_iter().map(|(c, l)| (c, format!("A{c}"), format!("{l}  VAUX{c}"))).collect();
    chans.push((XADC_DIE, "die".into(), "Die temperature".into()));
    if !chans.iter().any(|c| c.0 == side.xadc_sel) { side.xadc_sel = XADC_DIE; }
    let mut set: Option<(u8, Wave)> = None;
    let colw = ((ui.available_width() - 4.0) / chans.len() as f32).clamp(30.0, 60.0);
    ui.horizontal(|ui| {
        for (ch, short, long) in &chans {
            let die = *ch == XADC_DIE;
            ui.allocate_ui_with_layout(vec2(colw, 150.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                let sel = side.xadc_sel == *ch;
                if ui.selectable_label(sel, RichText::new(short).small()).on_hover_text(format!("{long}: choose it for the wave editor below")).clicked() { side.xadc_sel = *ch; }
                let mut w = sim.timeline.xadc_at(*ch, ti);
                let (lo, hi) = if die { (boardsim::XADC_DIE_MIN_C, boardsim::XADC_DIE_MAX_C) } else { (boardsim::XADC_V_MIN, boardsim::XADC_V_MAX) };
                ui.spacing_mut().slider_width = 100.0;
                let r = ui.add(egui::Slider::new(&mut w.off, lo..=hi).vertical().show_value(false).step_by(if die { 0.5 } else { 0.001 }))
                    .on_hover_text(format!("{long}: drag to set {} from the cursor time on", if w.shape == WaveShape::Dc { "it" } else { "the wave's offset" }));
                if r.changed() { side.xadc_sel = *ch; set = Some((*ch, w)); }
                let now = sim.timeline.xadc_at(*ch, t).at(t as f64);
                ui.label(RichText::new(if die { format!("{now:.1}°C") } else { format!("{now:.3}V") }).small().monospace().color(p.dim));
            });
        }
    });
    // the wave editor of the chosen input
    let ch = side.xadc_sel;
    let die = ch == XADC_DIE;
    let long = chans.iter().find(|c| c.0 == ch).map_or(String::new(), |c| c.2.clone());
    let mut w = sim.timeline.xadc_at(ch, ti);
    let before = w;
    ui.label(RichText::new(long).small().color(p.text));
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("xadc_shape").width(78.0).selected_text(match w.shape { WaveShape::Dc => "DC", WaveShape::Sine => "Sine", WaveShape::Triangle => "Triangle", WaveShape::Square => "Square" }).show_ui(ui, |ui| {
            for (s, n) in [(WaveShape::Dc, "DC"), (WaveShape::Sine, "Sine"), (WaveShape::Triangle, "Triangle"), (WaveShape::Square, "Square")] { ui.selectable_value(&mut w.shape, s, n); }
        });
        let unit = if die { " °C" } else { " V" };
        ui.add(egui::DragValue::new(&mut w.off).speed(if die { 0.5 } else { 0.001 }).fixed_decimals(if die { 1 } else { 3 }).suffix(unit)).on_hover_text("The value (DC) or the wave's offset; type a value or drag");
    });
    if w.shape != WaveShape::Dc {
        if before.shape == WaveShape::Dc { if w.amp == 0.0 { w.amp = if die { 10.0 } else { 0.1 }; } if w.period_ns == 0 { w.period_ns = 1_000_000; } }
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut w.amp).speed(if die { 0.5 } else { 0.001 }).fixed_decimals(if die { 1 } else { 3 }).prefix("± ").suffix(if die { " °C" } else { " V" })).on_hover_text("The amplitude (peak)");
            let mut us = w.period_ns as f64 / 1000.0;
            if ui.add(egui::DragValue::new(&mut us).range(0.001..=1_000_000.0).speed(1.0).suffix(" µs")).on_hover_text("The period (phase 0 at time 0)").changed() { w.period_ns = ((us * 1000.0).round() as u64).max(1); }
        });
    }
    if w != before { set = Some((ch, w)); }
    if let Some((c, w)) = set { sim.status = sim.set_xadc(ti, c, w); }
    // the DRP list up to the cursor, newest first
    let lines = sim.xadc_lines(t, 200);
    egui::ScrollArea::vertical().id_salt("xadc_log").max_height(120.0).show(ui, |ui| {
        if lines.is_empty() { ui.label(RichText::new(if sim.replay.is_some() { "No DRP access up to the cursor." } else { "Simulate to see the design's DRP accesses." }).small().color(p.dim)); }
        for l in &lines { ui.add(egui::Label::new(RichText::new(l).monospace().small()).truncate()).on_hover_text(l); }
    });
}

/// A part the design does not use (the panel's All parts option): its heading (its info button says how to use it) and a preview of its control, greyed out and not interactive,
/// and which of the board's lines (`pins`: the vendor's names from the board pack, `parts::needs_text`) a port needs to be on for the part to
/// take part.
fn unused_section(ui: &mut Ui, p: &Palette, k: u8, pins: &str) {
    let k = k.min(9);
    let name = ["Temperature", "Tilt", "Microphone", "Speaker (audio out)", "VGA monitor", "USB keyboard (PS/2)", "microSD card", "XADC (analog)", "Quad-SPI flash", "Ethernet"][k as usize];
    heading_x(ui, p, name, ABOUT[k as usize], &[], Some(pins));

    ui.add_enabled_ui(false, |ui| {
        ui.multiply_opacity(0.4);   // the drawn parts (thermometer, level) too, not only the widgets
        match k {
            0 => { ui.horizontal(|ui| {
                thermometer(ui, p, boardsim::DEFAULT_TEMP_C as f32);
                let mut c = boardsim::DEFAULT_TEMP_C;
                ui.spacing_mut().slider_width = 60.0;
                ui.add(egui::Slider::new(&mut c, boardsim::TEMP_MIN_C..=boardsim::TEMP_MAX_C).vertical().suffix(" °C").fixed_decimals(1));
            }); }
            1 => { let w = ui.available_width().min(SIDE_W - 12.0) * 0.6; let _ = tilt_2d(ui, p, (0.0, 0.0), w); }
            2 => { egui::ComboBox::from_id_salt("mic_src_unused").width(130.0).selected_text("Silence").show_ui(ui, |_| {}); }
            3 => { let _ = ui.button("Play sound"); }
            5 => { let mut on = true; ui.checkbox(&mut on, "Plugged in"); }
            6 => { let mut on = true; ui.checkbox(&mut on, "Inserted"); }
            7 => { let mut v = 0.0; ui.spacing_mut().slider_width = 60.0; ui.add(egui::Slider::new(&mut v, boardsim::XADC_V_MIN..=boardsim::XADC_V_MAX).vertical().suffix(" V")); }
            8 => { let _ = ui.button("Reset flash"); }
            9 => { let mut on = true; ui.checkbox(&mut on, "Cable in"); }
            _ => {
                let w = ui.available_width().min(SIDE_W - 12.0);
                let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.75).round() * 0.5), Sense::hover());
                ui.painter().rect_filled(r, 2.0, Color32::from_gray(20));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "no VGA output", egui::FontId::proportional(11.0), Color32::from_gray(140));
            }
        }
    });

}

/// The quick tilt buttons: a pad of eight arrows around a flat board (each arrow points the way the board leans down, by `step` degrees, both
/// ways for a corner), the whole-board positions (face up, face down, standing up) and the lean of the arrows. Returns the chosen (roll, pitch).
fn tilt_pad(ui: &mut Ui, p: &Palette, cur: (f64, f64), step: &mut f64) -> Option<(f64, f64)> {
    let mut out = None;
    let s = *step;
    let at = |a: (f64, f64)| (cur.0 - a.0).abs() < 0.5 && (cur.1 - a.1).abs() < 0.5;
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for row in [1i32, 0, -1] {
                ui.horizontal(|ui| {
                    for col in [-1i32, 0, 1] {
                        let target = (col as f64 * s, row as f64 * s);
                        let side = match col { -1 => "left", 1 => "right", _ => "" };
                        let end = match row { 1 => "far", -1 => "near", _ => "" };
                        let tip = match (side, end) {
                            ("", "") => "Flat, face up".to_string(),
                            (a, "") => format!("Lean {a} by {s:.0}° (the {a} edge goes down)"),
                            ("", b) => format!("Lean {} by {s:.0}° (the {b} edge goes down)", if b == "far" { "away from you" } else { "towards you" }),
                            (a, b) => format!("Lean {a} and {} by {s:.0}° each way (the {b} {a} corner goes down)", if b == "far" { "away" } else { "towards you" }),
                        };
                        if pad_button(ui, p, vec2(col as f32, -row as f32), at(target)).on_hover_text(tip).clicked() { out = Some(target); }
                    }
                });
            }
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for (label, a, tip) in [("Face up", (0.0, 0.0), "Flat on the table, parts on top"), ("Face down", (180.0, 0.0), "Flat on the table, upside down (turned over left to right)"),
                                    ("Standing up", (0.0, -90.0), "Standing on its near edge, the parts facing you")] {
                let r = ui.add(egui::Button::selectable(at(a), label).min_size(vec2(86.0, 26.0))).on_hover_text(tip);
                #[cfg(test)] ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("tilt_pad", label)), r.rect));
                if r.clicked() { out = Some(a); }
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Arrows lean").small().color(p.dim));
        for d in [15.0, 30.0, 45.0] { if ui.selectable_label(*step == d, RichText::new(format!("{d:.0}°")).small()).on_hover_text(format!("The arrows lean the board by {d:.0}°")).clicked() { *step = d; } }
    });
    out
}

/// One button of the tilt pad: an arrow in direction `dir` (screen: x right, y down; zero: a flat board), highlighted when its tilt is set.
fn pad_button(ui: &mut Ui, p: &Palette, dir: egui::Vec2, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 26.0), Sense::click());
    let pt = ui.painter_at(rect.expand(1.0));
    let v = ui.style().interact_selectable(&resp, on);
    pt.rect(rect, 4.0, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
    let c = rect.center();
    let col = if on { p.accent } else { v.fg_stroke.color };
    if dir == egui::Vec2::ZERO {
        let b = egui::Rect::from_center_size(c, vec2(14.0, 10.0));
        pt.rect_filled(b, 1.5, Color32::from_rgb(30, 110, 60));
        pt.rect_stroke(b, 1.5, Stroke::new(1.0, col), egui::StrokeKind::Outside);
    } else {
        let d = dir.normalized();
        pt.arrow(c - d * 7.0, d * 14.0, Stroke::new(2.0, col));
    }
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    #[cfg(test)] ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("tilt_pad", dir.x as i32, dir.y as i32)), rect));
    resp
}

/// Colour stops of the thermometer's liquid (degrees C, colour): violet when very cold, through blue, cyan and green (room temperature) to
/// amber, orange and red when hot. Own choice (2026-12-07), not taken from any product.
pub const TEMP_STOPS: [(f32, [u8; 3]); 7] = [
    (-40.0, [0x6A, 0x3D, 0xE8]), // violet: deep cold
    (-10.0, [0x2F, 0x6B, 0xE0]), // blue: below freezing
    (10.0, [0x1F, 0xB5, 0xC8]),  // cyan: cool
    (25.0, [0x3C, 0xB3, 0x71]),  // green: room temperature
    (45.0, [0xF2, 0xB5, 0x30]),  // amber: warm
    (70.0, [0xF0, 0x7A, 0x2A]),  // orange: hot
    (100.0, [0xD7, 0x26, 0x3D]), // red: very hot (and above)
];

/// The liquid's colour at `c` degrees C: linear between the stops of `TEMP_STOPS`, the end colours beyond them.
pub fn temp_color(c: f32) -> Color32 {
    let rgb = |v: [u8; 3]| Color32::from_rgb(v[0], v[1], v[2]);
    let (first, last) = (TEMP_STOPS[0], TEMP_STOPS[TEMP_STOPS.len() - 1]);
    if !(c > first.0) { return rgb(first.1); }
    if c >= last.0 { return rgb(last.1); }
    let k = TEMP_STOPS.windows(2).position(|w| c < w[1].0).unwrap_or(0);
    let ((t0, a), (t1, b)) = (TEMP_STOPS[k], TEMP_STOPS[k + 1]);
    let f = (c - t0) / (t1 - t0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
    Color32::from_rgb(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]))
}

/// A thermometer filled to `c` (degrees C) on the range of the setting.
fn thermometer(ui: &mut Ui, p: &Palette, c: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(46.0, 140.0), Sense::hover());
    let pt = ui.painter_at(rect.expand(2.0));
    let cx = rect.right() - 16.0; // the scale on the left of the tube
    let (top, bulb_c, r) = (rect.top() + 8.0, pos2(cx, rect.bottom() - 13.0), 11.0);
    let tube = egui::Rect::from_min_max(pos2(cx - 5.0, top), pos2(cx + 5.0, bulb_c.y));
    let glass = if p.dark { Color32::from_gray(70) } else { Color32::from_gray(225) };
    let red = temp_color(c);
    pt.rect_filled(tube, 5.0, glass);
    pt.circle_filled(bulb_c, r, glass);
    let (lo, hi) = (boardsim::TEMP_MIN_C as f32, boardsim::TEMP_MAX_C as f32);
    let f = ((c - lo) / (hi - lo)).clamp(0.0, 1.0);
    let fill_top = bulb_c.y - f * (bulb_c.y - top - 3.0);
    pt.rect_filled(egui::Rect::from_min_max(pos2(cx - 3.0, fill_top), pos2(cx + 3.0, bulb_c.y)), 3.0, red);
    pt.circle_filled(bulb_c, r - 3.0, red);
    // a darker edge keeps the light colours (cyan, amber) visible on the light theme's pale glass
    let edge = Stroke::new(1.0, red.gamma_multiply(0.6).to_opaque());
    pt.rect_stroke(egui::Rect::from_min_max(pos2(cx - 3.0, fill_top), pos2(cx + 3.0, bulb_c.y)), 3.0, edge, egui::StrokeKind::Outside);
    pt.circle_stroke(bulb_c, r - 3.0, edge);
    for k in [-25.0f32, 0.0, 25.0, 50.0, 75.0, 100.0] {
        let y = bulb_c.y - (k - lo) / (hi - lo) * (bulb_c.y - top - 3.0);
        pt.line_segment([pos2(cx - 10.0, y), pos2(cx - 6.0, y)], Stroke::new(1.0, p.dim));
        if k == 0.0 || k == 50.0 || k == 100.0 { pt.text(pos2(cx - 11.0, y), egui::Align2::RIGHT_CENTER, format!("{k:.0}"), egui::FontId::proportional(8.5), p.dim); }
    }
    pt.rect_stroke(tube, 5.0, Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
}

/// The spirit level: the handle marks the direction the board leans (drag it), the bubble floats to the other side. Returns a new (roll, pitch)
/// while dragged (within 90 degrees each way).
fn tilt_2d(ui: &mut Ui, p: &Palette, shown: (f32, f32), w: f32) -> Option<(f64, f64)> {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 0.8), Sense::click_and_drag());
    let pt = ui.painter_at(rect);
    let c = rect.center();
    let rad = rect.height() / 2.0 - 12.0;
    pt.circle_filled(c, rad, if p.dark { Color32::from_rgb(40, 58, 40) } else { Color32::from_rgb(214, 236, 200) });
    for k in [1.0 / 3.0, 2.0 / 3.0, 1.0] { pt.circle_stroke(c, rad * k, Stroke::new(1.0, p.border)); }
    pt.line_segment([c - vec2(rad, 0.0), c + vec2(rad, 0.0)], Stroke::new(1.0, p.border));
    pt.line_segment([c - vec2(0.0, rad), c + vec2(0.0, rad)], Stroke::new(1.0, p.border));
    let small = egui::FontId::proportional(8.5);
    pt.text(c + vec2(rad + 2.0, 0.0), egui::Align2::LEFT_CENTER, "R", small.clone(), p.dim);
    pt.text(c - vec2(rad + 2.0, 0.0), egui::Align2::RIGHT_CENTER, "L", small.clone(), p.dim);
    pt.text(c - vec2(0.0, rad + 1.0), egui::Align2::CENTER_BOTTOM, "far", small.clone(), p.dim);
    let off = |r: f32, pi: f32| vec2(r.clamp(-90.0, 90.0) / 90.0 * rad, -pi.clamp(-90.0, 90.0) / 90.0 * rad);
    let lean = off(shown.0, shown.1);
    let lean = if lean.length() > rad { lean * (rad / lean.length()) } else { lean };
    // the bubble: on the high side, as in a real level
    pt.circle_filled(c - lean, 9.0, Color32::from_rgba_unmultiplied(255, 255, 220, 190));
    pt.circle_stroke(c - lean, 9.0, Stroke::new(1.0, p.border));
    pt.circle_filled(c + lean, 5.0, p.accent);
    pt.line_segment([c, c + lean], Stroke::new(1.5, p.accent));
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Grab); }
    let resp = resp.on_hover_text("Drag the dot the way the board leans down (centre: flat; edge: 90°). The bubble floats to the high side.");
    if resp.dragged() || resp.clicked() {
        let q: Pos2 = resp.interact_pointer_pos()?;
        let mut d = q - c;
        if d.length() > rad { d *= rad / d.length(); }
        return Some(((d.x / rad * 90.0).round() as f64, (-d.y / rad * 90.0).round() as f64));
    }
    None
}

/// Rotation of the board (board frame to world frame: x right, y far, z up) for the tilt: R = Rx(-pitch) Ry(roll).
pub fn rot(roll: f32, pitch: f32) -> [[f32; 3]; 3] {
    let (sr, cr) = roll.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    // Rx(-p) = [[1,0,0],[0,cp,sp],[0,-sp,cp]], Ry(r) = [[cr,0,sr],[0,1,0],[-sr,0,cr]]
    [[cr, 0.0, sr], [-sp * sr, cp, sp * cr], [-cp * sr, -sp, cp * cr]]
}
fn mul(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] { [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) }

/// The board in 3D, seen from the front and above; drag it to tilt it (left-right: roll, up-down: pitch). Returns the new (roll, pitch) while
/// dragged (roll -180..180, so it can be turned over; pitch -90..90).
fn tilt_3d(ui: &mut Ui, p: &Palette, shown: (f32, f32), set: (f64, f64), w: f32) -> Option<(f64, f64)> {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 0.8), Sense::click_and_drag());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 4.0, if p.dark { Color32::from_gray(30) } else { Color32::from_gray(236) });
    let c = rect.center() + vec2(0.0, 4.0);
    let k = w * 0.36;
    let e = 50f32.to_radians(); // camera above the horizon
    let (se, ce) = e.sin_cos();
    let proj = |v: [f32; 3]| pos2(c.x + v[0] * k, c.y - (v[1] * se + v[2] * ce) * k);
    let depth = |v: [f32; 3]| v[1] * ce - v[2] * se; // larger: farther from the camera
    let m = rot(shown.0, shown.1);
    let (a, b, h) = (1.0f32, 0.63f32, 0.06f32);
    let corner = |x: f32, y: f32, z: f32| mul(&m, [x, y, z]);
    let top = [corner(-a, -b, h), corner(a, -b, h), corner(a, b, h), corner(-a, b, h)];
    let bot = [corner(-a, -b, -h), corner(a, -b, -h), corner(a, b, -h), corner(-a, b, -h)];
    // faces, far ones first
    let pcb = Color32::from_rgb(30, 110, 60);
    let mut faces: Vec<(f32, Vec<[f32; 3]>, Color32)> = vec![];
    for i in 0..4 { let j = (i + 1) % 4; faces.push((0.0, vec![top[i], top[j], bot[j], bot[i]], Color32::from_rgb(20, 70, 40))); }
    faces.push((0.0, top.to_vec(), pcb));
    faces.push((0.0, bot.to_vec(), Color32::from_rgb(24, 60, 36)));
    for f in faces.iter_mut() { f.0 = f.1.iter().map(|v| depth(*v)).sum::<f32>() / f.1.len() as f32; }
    faces.sort_by(|x, y| y.0.total_cmp(&x.0));
    for (_, vs, col) in &faces { pt.add(Shape::convex_polygon(vs.iter().map(|v| proj(*v)).collect(), *col, Stroke::new(1.0, Color32::from_rgb(12, 40, 22)))); }
    // landmarks on the top face, when it faces the camera: the display and the LED row at the near edge, the axes
    let n = mul(&m, [0.0, 0.0, 1.0]);
    if n[1] * -ce + n[2] * se > 0.0 {
        let on = |x: f32, y: f32| proj(corner(x, y, h + 0.001));
        pt.add(Shape::convex_polygon(vec![on(0.25, -0.5), on(0.85, -0.5), on(0.85, -0.3), on(0.25, -0.3)], Color32::from_gray(40), Stroke::NONE));
        for i in 0..8 { pt.circle_filled(on(-0.85 + i as f32 * 0.12, -0.52), 1.6, Color32::from_rgb(120, 230, 140)); }
        pt.arrow(on(0.0, 0.0), on(0.55, 0.0) - on(0.0, 0.0), Stroke::new(1.5, Color32::from_rgb(255, 120, 110)));
        pt.arrow(on(0.0, 0.0), on(0.0, 0.45) - on(0.0, 0.0), Stroke::new(1.5, Color32::from_rgb(130, 230, 130)));
        pt.text(on(0.62, 0.0), egui::Align2::LEFT_CENTER, "x", egui::FontId::proportional(9.0), Color32::WHITE);
        pt.text(on(0.0, 0.52), egui::Align2::CENTER_BOTTOM, "y", egui::FontId::proportional(9.0), Color32::WHITE);
    }
    // gravity
    let g0 = pos2(rect.right() - 14.0, rect.top() + 8.0);
    pt.arrow(g0, vec2(0.0, 22.0), Stroke::new(1.5, Color32::from_rgb(110, 170, 255)));
    pt.text(g0 - vec2(6.0, -6.0), egui::Align2::RIGHT_TOP, "g", egui::FontId::proportional(9.0), p.dim);
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Grab); }
    let resp = resp.on_hover_text("Drag the board: left or right rolls it, up or down pitches it (it can be turned over by rolling past 90°). Double-click: flat.");
    if resp.double_clicked() { return Some((0.0, 0.0)); }
    if resp.dragged() {
        let d = resp.drag_delta();
        if d.length_sq() > 0.0 {
            let r = (set.0 + d.x as f64 * 0.8).clamp(-180.0, 180.0).round();
            let pi = (set.1 - d.y as f64 * 0.8).clamp(-90.0, 90.0).round();
            return Some((r, pi));
        }
    }
    None
}

/// The run's sound as a strip (min and max per column) with the cursor.
fn waveform(ui: &mut Ui, p: &Palette, s: &[f32], end_ns: u64, cursor: u64) {
    let w = ui.available_width().min(SIDE_W - 12.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    let pt = ui.painter_at(rect);
    pt.rect_filled(rect, 3.0, p.editor);
    let peak = s.iter().fold(1e-6f32, |m, x| m.max(x.abs()));
    let cols = rect.width().max(1.0) as usize;
    for i in 0..cols {
        let (a, b) = (i * s.len() / cols, ((i + 1) * s.len() / cols).max(i * s.len() / cols + 1).min(s.len()));
        if a >= s.len() { break; }
        let (lo, hi) = s[a..b].iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        let x = rect.left() + i as f32 + 0.5;
        let y = |v: f32| rect.center().y - v / peak * (rect.height() / 2.0 - 2.0);
        pt.line_segment([pos2(x, y(hi)), pos2(x, y(lo).max(y(hi) + 1.0))], Stroke::new(1.0, p.wave_out));
    }
    let cx = rect.left() + rect.width() * (cursor as f32 / end_ns.max(1) as f32).clamp(0.0, 1.0);
    pt.line_segment([pos2(cx, rect.top()), pos2(cx, rect.bottom())], Stroke::new(1.0, p.cursor));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U-9b: every info text ends with one "On the real board" paragraph (the approved lines from the Nexys A7 reference manual).
    #[test]
    fn u9b_every_info_text_ends_with_the_real_board() {
        for t in ABOUT.iter().chain(std::iter::once(&PS2_MOUSE_ABOUT)) {
            let (model, board) = t.split_once("\n\nOn the real board: ").unwrap_or_else(|| panic!("no real-board line: {t}"));
            assert!(!model.is_empty() && board.ends_with('.') && !board.contains('\n'), "{t}");
        }
        assert!(ABOUT[0].contains("0x4B") && ABOUT[9].contains("LAN8720A") && PS2_MOUSE_ABOUT.contains("PIC24FJ128"));
    }

    /// The liquid's colour: violet at -40 °C and below, green at room temperature, red at 100 °C and above, halfway between two stops between them.
    #[test]
    fn the_thermometer_colour_goes_from_violet_to_red() {
        assert_eq!(temp_color(-60.0), Color32::from_rgb(0x6A, 0x3D, 0xE8));
        assert_eq!(temp_color(25.0), Color32::from_rgb(0x3C, 0xB3, 0x71));
        assert_eq!(temp_color(125.0), Color32::from_rgb(0xD7, 0x26, 0x3D));
        assert_eq!(temp_color(f32::NAN), Color32::from_rgb(0x6A, 0x3D, 0xE8));
        let mid = temp_color(57.5); // halfway between amber (45) and orange (70)
        assert_eq!((mid.r(), mid.g(), mid.b()), (0xF1, 0x98, 0x2D));
    }

    /// One frame of the tilt pad alone in a headless egui context, with `events`; returns what it chose.
    fn pad_frame(ctx: &egui::Context, p: &Palette, events: Vec<egui::Event>, t: f64, step: &mut f64) -> Option<(f64, f64)> {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))), events, time: Some(t), focused: true, ..Default::default() };
        let mut got = None;
        let mut o = ctx.run_ui(raw, |ui| { got = tilt_pad(ui, p, (0.0, 0.0), step); });
        o.textures_delta.clear();
        got
    }

    /// The tilt pad, clicked with the pointer in a headless egui context: each arrow leans the board the way it points (the way the 2D level's
    /// handle goes: x with roll, up with pitch), by the chosen step; the centre and Face up lay it flat, Face down turns it over, Standing up
    /// stands it on its near edge.
    #[test]
    fn the_tilt_pad_buttons_set_the_tilt_they_show() {
        let (p, ctx) = (crate::theme::palette(true), egui::Context::default());
        let mut step = 30.0;
        let mut t = 0.0;
        let mut click = |at: Pos2, step: &mut f64| -> Option<(f64, f64)> {
            let mut got = None;
            let pb = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for ev in [vec![egui::Event::PointerMoved(at)], vec![pb(true)], vec![pb(false)], vec![egui::Event::PointerGone]] {
                t += 0.05;
                if let Some(x) = pad_frame(&ctx, &p, ev, t, step) { got = Some(x); }
            }
            got
        };
        pad_frame(&ctx, &p, vec![], 0.0, &mut step);
        let rect = |k: egui::Id| ctx.data(|d| d.get_temp::<egui::Rect>(k)).expect("the pad was drawn");
        for row in [1i32, 0, -1] {
            for col in [-1i32, 0, 1] {
                let at = rect(egui::Id::new(("tilt_pad", col, -row))).center();
                let want = (col as f64 * 30.0, row as f64 * 30.0);
                assert_eq!(click(at, &mut step), Some(want), "arrow ({col}, {row})");
            }
        }
        step = 15.0;
        assert_eq!(click(rect(egui::Id::new(("tilt_pad", -1, 0))).center(), &mut step), Some((-15.0, 0.0)));
        for (label, want) in [("Face down", (180.0, 0.0)), ("Standing up", (0.0, -90.0)), ("Face up", (0.0, 0.0))] {
            assert_eq!(click(rect(egui::Id::new(("tilt_pad", label))).center(), &mut step), Some(want), "{label}");
        }
        // what the positions mean for the accelerometer: face down reads -1 g on z, standing up -1 g on y
        let g = boardsim::accel_g(180.0, 0.0); assert!((g[2] + 1.0).abs() < 1e-9 && g[0].abs() < 1e-9);
        let g = boardsim::accel_g(0.0, -90.0); assert!((g[1] - 1.0).abs() < 1e-9 || (g[1] + 1.0).abs() < 1e-9);
    }
    /// The drawing's rotation turns "up" into the accelerometer's reading of the core (`accel_g`): the reading is up in the board's frame, R^T z.
    #[test]
    fn the_3d_rotation_agrees_with_the_accelerometer_model() {
        for (r, pi) in [(0.0f32, 0.0f32), (30.0, 0.0), (0.0, 45.0), (-60.0, 20.0), (150.0, -30.0)] {
            let m = rot(r, pi);
            let up_in_board = [m[2][0], m[2][1], m[2][2]]; // third row of R = R^T applied to (0, 0, 1)
            let g = boardsim::accel_g(r as f64, pi as f64);
            for i in 0..3 { assert!((up_in_board[i] as f64 - g[i]).abs() < 1e-5, "{r} {pi}: {up_in_board:?} vs {g:?}"); }
        }
    }
}

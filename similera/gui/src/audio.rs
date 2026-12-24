// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! The PC's sound card for the board simulation (polish 2026-12-07): play the sound decoded from the simulated audio output. Windows' own
//! WinMM wave API (`winmm.dll`, part of Windows), 16-bit mono PCM, a blocking call meant for a worker thread. No crate is added. (The
//! recording from the PC's microphone was removed with report 71: the simulated microphone hears a WAV file or a generator.)

/// Sample rate used for playing.
pub const RATE: u32 = 48_000;
/// Longest sound played (seconds).
pub const MAX_S: f32 = 5.0;

/// The sound as 16-bit samples at `peak` (0..1) of full scale: -1..1 floats scaled so that the largest is `peak` (silence stays silence).
pub fn to_i16(s: &[f32], peak: f32) -> Vec<i16> {
    let m = s.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    let k = if m > 1e-6 { peak.clamp(0.0, 1.0) * 32767.0 / m } else { 0.0 };
    s.iter().map(|x| (x * k).round().clamp(-32767.0, 32767.0) as i16).collect()
}

/// `s` repeated (whole copies) until it lasts at least `secs`, at most `MAX_S`.
pub fn looped(s: &[f32], rate: u32, secs: f32) -> Vec<f32> {
    if s.is_empty() { return vec![]; }
    let want = ((secs.min(MAX_S) * rate as f32) as usize).max(s.len());
    let mut v = Vec::with_capacity(want + s.len());
    while v.len() < want { v.extend_from_slice(s); }
    v
}

/// Peak and RMS level (0..1 of full scale) of 16-bit samples.
#[cfg_attr(not(test), allow(dead_code))]
pub fn levels(s: &[i16]) -> (f32, f32) {
    if s.is_empty() { return (0.0, 0.0); }
    let peak = s.iter().map(|x| (*x as f32).abs()).fold(0.0, f32::max) / 32768.0;
    let rms = (s.iter().map(|x| (*x as f64 / 32768.0).powi(2)).sum::<f64>() / s.len() as f64).sqrt() as f32;
    (peak, rms)
}

/// Strength of the frequency `hz` in `s` (Goertzel), as an amplitude 0..1 of full scale (the sound-card smoke test).
#[cfg_attr(not(test), allow(dead_code))]
pub fn tone_level(s: &[i16], rate: u32, hz: f64) -> f64 {
    if s.is_empty() { return 0.0; }
    let w = 2.0 * std::f64::consts::PI * hz / rate as f64;
    let c = 2.0 * w.cos();
    let (mut a, mut b) = (0.0f64, 0.0f64);
    for x in s { let y = *x as f64 / 32768.0 + c * a - b; b = a; a = y; }
    let p = a * a + b * b - c * a * b;
    2.0 * p.max(0.0).sqrt() / s.len() as f64
}

#[cfg(windows)]
mod wave {
    use std::ffi::c_void;
    #[repr(C, packed)]
    pub struct WaveFormatEx { pub tag: u16, pub channels: u16, pub rate: u32, pub bytes_per_s: u32, pub block_align: u16, pub bits: u16, pub cb_size: u16 }
    #[repr(C)]
    pub struct WaveHdr { pub data: *mut u8, pub len: u32, pub recorded: u32, pub user: usize, pub flags: u32, pub loops: u32, pub next: *mut WaveHdr, pub reserved: usize }
    pub type H = *mut c_void;
    pub const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    pub const WHDR_DONE: u32 = 1;
    #[link(name = "winmm")]
    extern "system" {
        #[allow(dead_code)]
        pub fn waveOutGetNumDevs() -> u32;
        pub fn waveOutOpen(h: *mut H, dev: u32, fmt: *const WaveFormatEx, cb: usize, inst: usize, flags: u32) -> u32;
        pub fn waveOutPrepareHeader(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
        pub fn waveOutWrite(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
        pub fn waveOutUnprepareHeader(h: H, hdr: *mut WaveHdr, n: u32) -> u32;
        pub fn waveOutReset(h: H) -> u32;
        pub fn waveOutClose(h: H) -> u32;
    }
    pub fn fmt(rate: u32) -> WaveFormatEx { WaveFormatEx { tag: 1, channels: 1, rate, bytes_per_s: rate * 2, block_align: 2, bits: 16, cb_size: 0 } }
    pub fn done(h: &WaveHdr) -> bool { unsafe { std::ptr::read_volatile(&h.flags) & WHDR_DONE != 0 } }
}

/// Number of sound outputs Windows reports.
#[cfg(windows)]
#[cfg_attr(not(test), allow(dead_code))]
pub fn devices() -> u32 { unsafe { wave::waveOutGetNumDevs() } }
#[cfg(not(windows))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn devices() -> u32 { 0 }

/// Play 16-bit mono samples on the default output and wait until they have been played (or `stop` is set).
#[cfg(windows)]
pub fn play(s: &[i16], rate: u32, stop: Option<&std::sync::atomic::AtomicBool>) -> Result<(), String> {
    use wave::*;
    if s.is_empty() { return Ok(()); }
    let n = s.len().min((MAX_S * rate as f32) as usize);
    let mut buf: Vec<u8> = s[..n].iter().flat_map(|x| x.to_le_bytes()).collect();
    let f = fmt(rate);
    let mut h: H = std::ptr::null_mut();
    unsafe {
        let r = waveOutOpen(&mut h, WAVE_MAPPER, &f, 0, 0, 0);
        if r != 0 { return Err(format!("the sound output could not be opened (WinMM error {r})")); }
        let mut hdr = WaveHdr { data: buf.as_mut_ptr(), len: buf.len() as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: std::ptr::null_mut(), reserved: 0 };
        let sz = std::mem::size_of::<WaveHdr>() as u32;
        let mut r = waveOutPrepareHeader(h, &mut hdr, sz);
        if r == 0 { r = waveOutWrite(h, &mut hdr, sz); }
        if r == 0 {
            let limit = web_time::Instant::now() + std::time::Duration::from_secs_f32(n as f32 / rate as f32 + 2.0);
            while !done(&hdr) && web_time::Instant::now() < limit {
                if stop.map_or(false, |x| x.load(std::sync::atomic::Ordering::Relaxed)) { break; }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        waveOutReset(h);
        waveOutUnprepareHeader(h, &mut hdr, sz);
        waveOutClose(h);
        if r != 0 { return Err(format!("the sound could not be played (WinMM error {r})")); }
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn play(_s: &[i16], _rate: u32, _stop: Option<&std::sync::atomic::AtomicBool>) -> Result<(), String> {
    // SIMILERA Web (EW-4): returns at once (the Windows version waits until the sound has played, which would hold the page)
    if crate::web::WEB { return Err("playing the sound is not available in SIMILERA Web: play it in the desktop SIMILERA".into()); }
    Err("sound output is only available on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_looping_and_levels() {
        assert_eq!(to_i16(&[0.0, 0.5, -1.0], 0.5), vec![0, 8192, -16384]);
        assert_eq!(to_i16(&[0.0; 3], 0.5), vec![0; 3]);
        assert_eq!(looped(&[1.0, 2.0], 4, 1.0).len(), 4);
        assert_eq!(looped(&[1.0; 3], 4, 1.0).len(), 6);
        let s: Vec<i16> = (0..4800).map(|i| (16384.0 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / 48_000.0).sin()) as i16).collect();
        let (pk, rms) = levels(&s);
        assert!((pk - 0.5).abs() < 0.01 && (rms - 0.3536).abs() < 0.01, "{pk} {rms}");
        assert!((tone_level(&s, 48_000, 1000.0) - 0.5).abs() < 0.02);
        assert!(tone_level(&s, 48_000, 1500.0) < 0.02);
    }

    /// Smoke test of the real sound card (run by hand: `cargo test -p similera --bin similera audio -- --ignored --nocapture`): plays a 1 kHz
    /// beep of 0.6 s at a quarter of full scale on the default output.
    #[test]
    #[ignore]
    fn sound_card_play_smoke_test() {
        println!("sound outputs {}", devices());
        let beep: Vec<i16> = (0..(0.6 * RATE as f32) as usize).map(|i| (8192.0 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / RATE as f64).sin()) as i16).collect();
        let played = play(&beep, RATE, None);
        println!("play: {played:?}");
        assert!(played.is_ok());
    }
}

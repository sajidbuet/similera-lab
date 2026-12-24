// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// The microphone's WAV file (report 71 section 3.3): SIMILERA's own RIFF reader. Chunks `fmt ` and `data` are read and the others skipped
// (an odd chunk size is followed by a pad byte); PCM 8/16/24/32 bits and float 32 bits (format tag 1 or 3, or WAVE_FORMAT_EXTENSIBLE with
// the PCM or float subformat), each made 16-bit; the channels are averaged; the rate (8 000 to 192 000 per second) is used as it is.
use std::path::Path;

/// Lowest and highest sample rate taken.
pub const RATE_MIN: u32 = 8_000;
pub const RATE_MAX: u32 = 192_000;

/// What the file says about itself.
#[derive(Clone, Debug, PartialEq)]
pub struct WavInfo { pub rate: u32, pub channels: u16, pub bits: u16, pub float: bool, pub frames: usize }
impl WavInfo {
    /// Its length in seconds.
    pub fn secs(&self) -> f64 { self.frames as f64 / self.rate.max(1) as f64 }
    /// For the GUI and the log: "48 000 per second, 2 channels, 16-bit PCM, 1.50 s".
    pub fn text(&self) -> String {
        format!("{} per second, {} channel{}, {}-bit {}, {:.2} s", self.rate, self.channels, if self.channels == 1 { "" } else { "s" }, self.bits, if self.float { "float" } else { "PCM" }, self.secs())
    }
}

/// The file's samples: its header, the samples (16-bit, the channels averaged) and notes (a `data` chunk cut short by the end of the file).
#[derive(Clone, Debug, PartialEq)]
pub struct Wav { pub info: WavInfo, pub samples: Vec<i16>, pub notes: Vec<String> }

/// Reads the WAV file `path`.
pub fn read(path: &Path) -> Result<Wav, String> {
    let bytes = crate::fsx::read(path).map_err(|_| format!("the WAV file {} was not found", path.display()))?;
    parse(&bytes, &path.display().to_string(), true)
}
/// Its header only (the samples are not converted).
pub fn info(path: &Path) -> Result<WavInfo, String> {
    let bytes = crate::fsx::read(path).map_err(|_| format!("the WAV file {} was not found", path.display()))?;
    parse(&bytes, &path.display().to_string(), false).map(|w| w.info)
}

fn u16le(b: &[u8], i: usize) -> u16 { u16::from_le_bytes([b[i], b[i + 1]]) }
fn u32le(b: &[u8], i: usize) -> u32 { u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) }

/// The file's bytes (`name` for the messages); `samples`: convert the samples too.
pub fn parse(b: &[u8], name: &str, samples: bool) -> Result<Wav, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" { return Err(format!("{name} is not a WAV file (no RIFF/WAVE header)")); }
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // (tag, channels, rate, bits)
    let mut data: Option<(usize, usize)> = None;
    let mut notes = vec![];
    let mut i = 12;
    while i + 8 <= b.len() {
        let (id, size) = (&b[i..i + 4], u32le(b, i + 4) as usize);
        let body = i + 8;
        if id == b"fmt " && size >= 16 && body + 16 <= b.len() {
            let mut tag = u16le(b, body);
            // WAVE_FORMAT_EXTENSIBLE: the subformat GUID's first two bytes are the format tag
            if tag == 0xFFFE && size >= 40 && body + 26 <= b.len() { tag = u16le(b, body + 24); }
            fmt = Some((tag, u16le(b, body + 2), u32le(b, body + 4), u16le(b, body + 14)));
        } else if id == b"data" {
            let end = body.saturating_add(size);
            if end > b.len() { notes.push(format!("the data chunk runs past the end of the file: read up to the end ({} of {size} bytes)", b.len() - body)); }
            data = Some((body, end.min(b.len())));
            if fmt.is_some() { break; }
        }
        i = body.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, channels, rate, bits) = fmt.ok_or_else(|| format!("{name} is not a WAV file (no fmt chunk)"))?;
    let float = tag == 3;
    if !((tag == 1 && matches!(bits, 8 | 16 | 24 | 32)) || (float && bits == 32)) {
        return Err(format!("{name}: format {tag}, {bits} bits is not supported (PCM 8/16/24/32 bits or float 32 bits)"));
    }
    if !(RATE_MIN..=RATE_MAX).contains(&rate) { return Err(format!("{name}: {rate} samples per second is outside 8 000-192 000")); }
    if channels == 0 { return Err(format!("{name}: the file has no channels")); }
    let (d0, d1) = data.ok_or_else(|| format!("{name} is not a WAV file (no data chunk)"))?;
    let (bps, ch) = (bits as usize / 8, channels as usize);
    let frames = (d1 - d0) / (bps * ch);
    let mut out = vec![];
    if samples {
        out.reserve(frames);
        let one = |j: usize| -> f64 {
            let s = &b[j..j + bps];
            match (bps, float) {
                (1, _) => ((s[0] as i32 - 128) << 8) as f64,
                (2, _) => i16::from_le_bytes([s[0], s[1]]) as f64,
                (3, _) => i16::from_le_bytes([s[1], s[2]]) as f64,
                (4, false) => i16::from_le_bytes([s[2], s[3]]) as f64,
                _ => (f32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f64).clamp(-1.0, 1.0) * 32767.0,
            }
        };
        for f in 0..frames {
            let base = d0 + f * bps * ch;
            let sum: f64 = (0..ch).map(|c| one(base + c * bps).round()).sum();
            out.push((sum / ch as f64).round().clamp(-32768.0, 32767.0) as i16);
        }
    }
    Ok(Wav { info: WavInfo { rate, channels, bits, float, frames }, samples: out, notes })
}

/// A WAV file of 16-bit PCM samples (the tests write their inputs with it).
pub fn write16(path: &Path, rate: u32, channels: u16, samples: &[i16]) -> std::io::Result<()> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    crate::fsx::write(path, build(1, channels, rate, 16, &data, &[]))
}

/// The bytes of a WAV file: format `tag`, `extra` chunks before `data`.
pub fn build(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8], extra: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut v = b"RIFF\0\0\0\0WAVE".to_vec();
    let align = channels * bits / 8;
    v.extend(b"fmt ");
    v.extend(16u32.to_le_bytes());
    for x in [tag, channels] { v.extend(x.to_le_bytes()); }
    v.extend(rate.to_le_bytes());
    v.extend((rate * align as u32).to_le_bytes());
    for x in [align, bits] { v.extend(x.to_le_bytes()); }
    for (id, body) in extra {
        v.extend(*id);
        v.extend((body.len() as u32).to_le_bytes());
        v.extend(*body);
        if body.len() % 2 == 1 { v.push(0); }
    }
    v.extend(b"data");
    v.extend((data.len() as u32).to_le_bytes());
    v.extend(data);
    let n = (v.len() - 8) as u32;
    v[4..8].copy_from_slice(&n.to_le_bytes());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_becomes_16_bits() {
        let p = |b: &[u8]| parse(b, "t.wav", true).unwrap();
        // PCM 8 bits: unsigned
        assert_eq!(p(&build(1, 1, 8000, 8, &[128, 255, 0], &[])).samples, vec![0, 127 << 8, -128 << 8]);
        // 16 bits as is
        assert_eq!(p(&build(1, 1, 48000, 16, &[0x34, 0x12, 0x00, 0x80], &[])).samples, vec![0x1234, -32768]);
        // 24 and 32 bits: the top 16 bits
        assert_eq!(p(&build(1, 1, 48000, 24, &[0xFF, 0x34, 0x12], &[])).samples, vec![0x1234]);
        assert_eq!(p(&build(1, 1, 48000, 32, &[0xFF, 0xFF, 0x34, 0x12], &[])).samples, vec![0x1234]);
        // float 32: clamped to +-1, x 32767, rounded
        let f: Vec<u8> = [0.5f32, -2.0, 1.0].iter().flat_map(|x| x.to_le_bytes()).collect();
        let w = p(&build(3, 1, 44100, 32, &f, &[]));
        assert_eq!(w.samples, vec![16384, -32767, 32767]);
        assert!(w.info.float && w.info.text().contains("32-bit float"), "{}", w.info.text());
        // WAVE_FORMAT_EXTENSIBLE (tag FFFEh) with the PCM subformat (its GUID starts 01 00)
        let mut fmt = vec![];
        for x in [0xFFFEu16, 1] { fmt.extend(x.to_le_bytes()); }
        for x in [48000u32, 96000] { fmt.extend(x.to_le_bytes()); }
        for x in [2u16, 16, 22, 16] { fmt.extend(x.to_le_bytes()); } // block align, bits, extension size, valid bits
        fmt.extend(0u32.to_le_bytes()); // channel mask
        fmt.extend(1u16.to_le_bytes());
        fmt.extend([0u8; 14]);
        let mut x = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        x.extend((fmt.len() as u32).to_le_bytes());
        x.extend(&fmt);
        x.extend(b"data");
        x.extend(2u32.to_le_bytes());
        x.extend([1u8, 0]);
        assert_eq!(p(&x).samples, vec![1]);
    }

    #[test]
    fn channels_are_averaged_and_other_chunks_skipped() {
        // two channels, 100 and 201 -> 151 (rounded); a LIST chunk of odd size (with its pad byte) before data
        let d: Vec<u8> = [100i16, 201, -4, -6].iter().flat_map(|s| s.to_le_bytes()).collect();
        let w = parse(&build(1, 2, 48000, 16, &d, &[(b"LIST", b"abc")]), "t.wav", true).unwrap();
        assert_eq!((w.samples, w.info.frames, w.info.channels), (vec![151, -5], 2, 2));
        assert!(w.notes.is_empty());
    }

    #[test]
    fn a_short_data_chunk_is_read_to_the_end_with_a_note() {
        let mut b = build(1, 1, 48000, 16, &[1, 0, 2, 0, 3, 0], &[]);
        b.truncate(b.len() - 2);
        let w = parse(&b, "t.wav", true).unwrap();
        assert_eq!(w.samples, vec![1, 2]);
        assert!(w.notes[0].contains("past the end of the file"), "{:?}", w.notes);
    }

    #[test]
    fn errors_name_the_file_and_the_cause() {
        assert_eq!(read(Path::new("no/such.wav")).unwrap_err(), format!("the WAV file {} was not found", Path::new("no/such.wav").display()));
        assert_eq!(parse(b"RIFX0000WAVE", "a.wav", true).unwrap_err(), "a.wav is not a WAV file (no RIFF/WAVE header)");
        assert_eq!(parse(&build(1, 1, 48000, 12, &[0, 0], &[]), "a.wav", true).unwrap_err(), "a.wav: format 1, 12 bits is not supported (PCM 8/16/24/32 bits or float 32 bits)");
        assert_eq!(parse(&build(3, 1, 48000, 64, &[0; 8], &[]), "a.wav", true).unwrap_err(), "a.wav: format 3, 64 bits is not supported (PCM 8/16/24/32 bits or float 32 bits)");
        assert_eq!(parse(&build(1, 1, 4000, 16, &[0, 0], &[]), "a.wav", true).unwrap_err(), "a.wav: 4000 samples per second is outside 8 000-192 000");
    }
}

// Copyright (c) 2026 Sajid Muhaimin Choudhury.
// Local time without a date/time dependency: GetLocalTime on Windows, the browser's local time in SIMILERA Web (plat::local_offset_s), UTC
// elsewhere (tests on other systems).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tm { pub y: i32, pub mo: u32, pub d: u32, pub h: u32, pub mi: u32, pub s: u32 }

#[cfg(windows)]
pub fn now() -> Tm {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime { y: u16, mo: u16, dow: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16 }
    extern "system" { fn GetLocalTime(t: *mut SystemTime); }
    let mut t = SystemTime::default();
    // SAFETY: GetLocalTime only writes the SYSTEMTIME structure it is given.
    unsafe { GetLocalTime(&mut t) };
    Tm { y: t.y as i32, mo: t.mo as u32, d: t.d as u32, h: t.h as u32, mi: t.mi as u32, s: t.s as u32 }
}

#[cfg(not(windows))]
pub fn now() -> Tm {
    let utc = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    // in a browser: the browser's local time (crate::plat::local_offset_s); 0 on other systems
    from_epoch((utc + crate::plat::local_offset_s()).max(0) as u64)
}

/// Civil date from seconds since 1970-01-01 (UTC; days-from-civil inverse, Howard Hinnant's algorithm).
pub fn from_epoch(secs: u64) -> Tm {
    let days = (secs / 86400) as i64;
    let rem = (secs % 86400) as u32;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Tm { y: (if mo <= 2 { y + 1 } else { y }) as i32, mo, d, h: rem / 3600, mi: rem % 3600 / 60, s: rem % 60 }
}

impl Tm {
    /// `20261203-101502`
    pub fn id(&self) -> String { format!("{:04}{:02}{:02}-{:02}{:02}{:02}", self.y, self.mo, self.d, self.h, self.mi, self.s) }
    /// `2026-12-03T10:15:02`
    pub fn iso(&self) -> String { format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", self.y, self.mo, self.d, self.h, self.mi, self.s) }
    /// `10:15:02`
    pub fn hms(&self) -> String { format!("{:02}:{:02}:{:02}", self.h, self.mi, self.s) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn epoch_dates() {
        assert_eq!(from_epoch(0).iso(), "1970-01-01T00:00:00");
        assert_eq!(from_epoch(1_796_292_902).iso(), "2026-12-03T10:15:02"); // 2026-12-03 10:15:02 UTC
        assert_eq!(from_epoch(951_782_400).iso(), "2000-02-29T00:00:00");
    }
    #[test]
    fn id_format() { assert_eq!(from_epoch(1_796_292_902).id(), "20261203-101502"); }
}

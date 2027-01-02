// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! D2XX transport. `ftd2xx.dll` is loaded **at run time** (libloading): the program starts without it and reports `LDR-010` when a load or
//! detect needs it. No FTDI file is bundled or linked by this crate (redistribution terms: docs/research/54-d2xx-loader.md section 2).
//!
//! The function signatures and constants below are from the D2XX Programmer's Guide as far as it could be checked: FTDI's server answered
//! HTTP 403 to automated requests, so the guide PDF itself was **not read** here; the signatures are therefore **inferred** (from the
//! guide's search-result excerpts for FT_Open, FT_SetBitMode and the MPSSE mode value 0x02, and from the long-standing `ftd2xx.h` layout)
//! and must be confirmed against the guide by the author or on the lab PC before the first load. Hardware use: not run.
use crate::transport::{LdrError, Transport};
use std::ffi::c_void;

pub type FtStatus = u32;
pub const FT_OK: FtStatus = 0;
pub const FT_DEVICE_NOT_FOUND: FtStatus = 2;
pub const FT_DEVICE_NOT_OPENED: FtStatus = 3;
pub const FT_IO_ERROR: FtStatus = 4;
pub const FT_BITMODE_RESET: u8 = 0x00;
pub const FT_BITMODE_MPSSE: u8 = 0x02;
pub const FT_PURGE_RX: u32 = 1;
pub const FT_PURGE_TX: u32 = 2;
/// Mask passed with `FT_SetBitMode(.., FT_BITMODE_MPSSE)`. xc3sprog and openFPGALoader pass 0xFB (docs/research/59-urjtag-xc3sprog-d2xx.md
/// section 4 and report 54) [D for their source]; whether the mask matters once command 0x80 sets the pin directions: Could not verify
/// (AN_108 and the D2XX guide were not read). Author decision 2026-12-06: use 0xFB.
pub const MPSSE_PIN_MASK: u8 = 0xFB;
/// Longest wait for the drain echo before `FT_Close` [I]: long enough for a 64 KiB queue at the 30 MHz MPSSE clock, short for a cancel.
pub const DRAIN_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// How long a held board is tried again. After a load that was ended by force the driver held it for 1.4 s and for more than 6 s (2027-01-02, 2 of 8 times).
pub const OPEN_WAIT: std::time::Duration = std::time::Duration::from_millis(2000);

/// How a drain before close ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drain { Echoed, TimedOut, Failed }

/// Drains the chip before close (idea from xc3sprog's `deinit`, report 59 section 4) [I]: writes the bad-command probe `AB 87` and reads what the
/// chip sends back until the echo `FA AB` arrives, so commands still queued are executed and their answers taken off the line instead of being
/// cut off by `FT_Close`. `write` sends bytes (false on failure); `avail` returns the bytes available now (`None` on failure). Hardware: not run.
pub fn drain_with(write: &mut dyn FnMut(&[u8]) -> bool, avail: &mut dyn FnMut() -> Option<Vec<u8>>, wait: std::time::Duration) -> Drain {
    use crate::mpsse::{BAD_COMMAND, SEND_IMMEDIATE};
    if !write(&[BAD_COMMAND, SEND_IMMEDIATE]) { return Drain::Failed; }
    let start = std::time::Instant::now();
    let mut tail: Vec<u8> = Vec::new();
    loop {
        let Some(b) = avail() else { return Drain::Failed; };
        if !b.is_empty() {
            tail.extend_from_slice(&b);
            if tail.windows(2).any(|w| w == [0xFA, BAD_COMMAND]) { return Drain::Echoed; }
            let keep = tail.len().min(1);
            tail.drain(..tail.len() - keep);
        }
        if start.elapsed() >= wait { return Drain::TimedOut; }
        if b.is_empty() { std::thread::sleep(std::time::Duration::from_micros(200)); }
    }
}
/// `ID` of the list node = (VID << 16) | PID. Digilent's FT2232H boards: 0403:6010.
pub const ID_FT2232H: u32 = 0x0403_6010;

#[cfg(windows)]
pub const DLL_NAME: &str = "ftd2xx.dll";
#[cfg(not(windows))]
pub const DLL_NAME: &str = "libftd2xx.so";

/// `FT_DEVICE_LIST_INFO_NODE` (inferred layout: ULONG Flags, ULONG Type, ULONG ID, DWORD LocId, char SerialNumber[16], char Description[64], FT_HANDLE).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DeviceListNode { pub flags: u32, pub typ: u32, pub id: u32, pub loc_id: u32, pub serial: [u8; 16], pub description: [u8; 64], pub handle: *mut c_void }

impl DeviceListNode {
    pub fn zeroed() -> DeviceListNode { DeviceListNode { flags: 0, typ: 0, id: 0, loc_id: 0, serial: [0; 16], description: [0; 64], handle: std::ptr::null_mut() } }
    fn cstr(b: &[u8]) -> String { let n = b.iter().position(|c| *c == 0).unwrap_or(b.len()); String::from_utf8_lossy(&b[..n]).to_string() }
    pub fn serial(&self) -> String { Self::cstr(&self.serial) }
    pub fn description(&self) -> String { Self::cstr(&self.description) }
    /// Bit 0 of `Flags`: the port is open (by this or another process).
    pub fn is_open(&self) -> bool { self.flags & 1 != 0 }
    pub fn summary(&self) -> String { format!("{:04X}:{:04X} \"{}\" serial {} loc {:#x}{}", self.id >> 16, self.id & 0xFFFF, self.description(), self.serial(), self.loc_id, if self.is_open() { " [open]" } else { "" }) }
}

/// Which listed node is channel A of a Digilent FT2232H (the JTAG channel): VID/PID 0403:6010 and a serial number or description ending in `A`.
/// The suffix convention is **inferred** (FTDI lists the two channels of an FT2232H as `<serial>A` and `<serial>B`); not seen on a board here.
pub fn pick_channel_a(list: &[DeviceListNode]) -> Option<usize> {
    list.iter().position(|n| n.id == ID_FT2232H && (n.serial().ends_with('A') || n.description().trim_end().ends_with(" A")))
}

/// The USB chip of a Tang Nano board: the author's 9K lists its channels as `USB Debugger A` and `B` with the serials `A` and `B` (2027-01-02); other
/// firmware of Sipeed calls itself `Sipeed-Debug` or `JTAG Debugger` (openFPGALoader's table).
pub fn is_sipeed(n: &DeviceListNode) -> bool { let d = n.description().to_ascii_lowercase(); !d.contains("digilent") && (d.contains("debug") || d.contains("sipeed")) }

/// Every channel A in the list, the boards of the project's kind first (`gowin`; None: in the list's order).
pub fn channels_a(list: &[DeviceListNode], gowin: Option<bool>) -> Vec<usize> {
    let mut v: Vec<usize> = (0..list.len()).filter(|i| pick_channel_a(&list[*i..*i + 1]).is_some()).collect();
    if let Some(g) = gowin { v.sort_by_key(|i| is_sipeed(&list[*i]) != g); }
    v
}

/// Why no channel A could be used (board run 2026-12-14): a node the driver lists without its id and serial, or marked open, is a channel another
/// program holds open (FTDI lists such a node as `0000:0000` with no name), so the answer is LDR-003, not "no board"; channel B of a Digilent
/// FT2232 listed without channel A means interface 0 is on another driver (LDR-002 with `other_driver`).
pub fn why_no_channel_a(list: &[DeviceListNode]) -> LdrError {
    if list.iter().any(|n| n.is_open() || (n.id == 0 && n.serial().is_empty())) {
        return LdrError::OpenFailed { what: "FT_Open (channel A is open in another program: the FTDI driver lists it without its name)".into(), code: FT_DEVICE_NOT_OPENED };
    }
    let b = list.iter().any(|n| n.id == ID_FT2232H && (n.serial().ends_with('B') || n.description().trim_end().ends_with(" B")));
    LdrError::NoDevice { listed: list.iter().map(|n| n.summary()).collect(), other_driver: b }
}

type FnCreateList = unsafe extern "system" fn(*mut u32) -> FtStatus;
type FnGetList = unsafe extern "system" fn(*mut DeviceListNode, *mut u32) -> FtStatus;
type FnOpen = unsafe extern "system" fn(i32, *mut *mut c_void) -> FtStatus;
type FnClose = unsafe extern "system" fn(*mut c_void) -> FtStatus;
type FnReset = unsafe extern "system" fn(*mut c_void) -> FtStatus;
type FnSetBitMode = unsafe extern "system" fn(*mut c_void, u8, u8) -> FtStatus;
type FnSetLatency = unsafe extern "system" fn(*mut c_void, u8) -> FtStatus;
type FnSetUsb = unsafe extern "system" fn(*mut c_void, u32, u32) -> FtStatus;
type FnSetTimeouts = unsafe extern "system" fn(*mut c_void, u32, u32) -> FtStatus;
type FnPurge = unsafe extern "system" fn(*mut c_void, u32) -> FtStatus;
type FnRw = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> FtStatus;
type FnQueue = unsafe extern "system" fn(*mut c_void, *mut u32) -> FtStatus;

/// The function table of a loaded `ftd2xx.dll`. Dropping it unloads the DLL.
pub struct Api {
    #[cfg(not(target_arch = "wasm32"))]
    _lib: libloading::Library,
    create_list: FnCreateList, get_list: FnGetList, open: FnOpen, close: FnClose, reset: FnReset, set_bit_mode: FnSetBitMode,
    set_latency: FnSetLatency, set_usb: FnSetUsb, set_timeouts: FnSetTimeouts, purge: FnPurge, write: FnRw, read: FnRw, queue: FnQueue,
}

impl Api {
    /// SIMILERA Web (report 78): a browser has no D2XX; every load is the `LDR-010` error, so the loader is reported as absent.
    #[cfg(target_arch = "wasm32")]
    pub fn load_from(name: &str) -> Result<Api, LdrError> { Err(LdrError::DllMissing { tried: name.to_string(), why: "the board loader is not available in a web browser".into() }) }
    /// Loads the DLL by name (the normal Windows search order) or by an explicit path. A failure is an error value, `LDR-010`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_from(name: &str) -> Result<Api, LdrError> {
        // SAFETY: loading a DLL runs its initialisation code; the DLL is FTDI's driver library the user has installed.
        let lib = unsafe { libloading::Library::new(name) }.map_err(|e| LdrError::DllMissing { tried: name.to_string(), why: e.to_string() })?;
        macro_rules! sym { ($n:literal, $t:ty) => { *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| LdrError::DllMissing { tried: name.to_string(), why: format!("{} not found: {e}", $n) })? } }
        let api = Api {
            create_list: sym!("FT_CreateDeviceInfoList", FnCreateList), get_list: sym!("FT_GetDeviceInfoList", FnGetList), open: sym!("FT_Open", FnOpen),
            close: sym!("FT_Close", FnClose), reset: sym!("FT_ResetDevice", FnReset), set_bit_mode: sym!("FT_SetBitMode", FnSetBitMode),
            set_latency: sym!("FT_SetLatencyTimer", FnSetLatency), set_usb: sym!("FT_SetUSBParameters", FnSetUsb), set_timeouts: sym!("FT_SetTimeouts", FnSetTimeouts),
            purge: sym!("FT_Purge", FnPurge), write: sym!("FT_Write", FnRw), read: sym!("FT_Read", FnRw), queue: sym!("FT_GetQueueStatus", FnQueue),
            _lib: lib,
        };
        Ok(api)
    }

    pub fn load() -> Result<Api, LdrError> { Api::load_from(DLL_NAME) }

    /// Lists the FTDI devices the D2XX driver sees (read-only; opens nothing).
    pub fn list(&self) -> Result<Vec<DeviceListNode>, LdrError> {
        let mut n = 0u32;
        // SAFETY: `n` is a valid out-pointer.
        let st = unsafe { (self.create_list)(&mut n) };
        if st != FT_OK { return Err(LdrError::Io { what: "FT_CreateDeviceInfoList".into(), code: st }); }
        if n == 0 { return Ok(vec![]); }
        let mut v = vec![DeviceListNode::zeroed(); n as usize];
        let mut m = n;
        // SAFETY: `v` has room for `n` nodes, as the call requires.
        let st = unsafe { (self.get_list)(v.as_mut_ptr(), &mut m) };
        if st != FT_OK { return Err(LdrError::Io { what: "FT_GetDeviceInfoList".into(), code: st }); }
        v.truncate(m as usize);
        Ok(v)
    }
}

/// An open channel in MPSSE mode.
pub struct D2xxTransport { api: Api, handle: *mut c_void, pub info: DeviceListNode }

impl D2xxTransport {
    /// Opens channel A of the first Digilent FT2232H and puts it in MPSSE mode: reset, purge, latency 1 ms, USB transfer size 64 KiB,
    /// timeouts 3 s, bit mode reset then MPSSE with mask [`MPSSE_PIN_MASK`] (the sequence of AN_135 as the D2XX calls). Dropping it drains, purges and closes. Needs `ftd2xx.dll` and the FTDI driver on that channel.
    pub fn open_digilent() -> Result<D2xxTransport, LdrError> { D2xxTransport::open_nth(None, 0).map(|x| x.0) }

    /// Opens the `k`-th board of `channels_a`; also says how many there are.
    ///
    /// A board that is held is tried again for [`OPEN_WAIT`]: the driver keeps it for a while after a program that used it has ended.
    pub fn open_nth(gowin: Option<bool>, k: usize) -> Result<(D2xxTransport, usize), LdrError> {
        let t = std::time::Instant::now();
        loop {
            match D2xxTransport::try_open_nth(gowin, k) {
                Err(LdrError::OpenFailed { code: FT_DEVICE_NOT_OPENED, .. }) if t.elapsed() < OPEN_WAIT => std::thread::sleep(std::time::Duration::from_millis(100)),
                r => return r,
            }
        }
    }

    fn try_open_nth(gowin: Option<bool>, k: usize) -> Result<(D2xxTransport, usize), LdrError> {
        let api = Api::load()?;
        let list = api.list()?;
        let all = channels_a(&list, gowin);
        let Some(&i) = all.get(k) else { return Err(why_no_channel_a(&list)); };
        let info = list[i];
        if info.is_open() { return Err(LdrError::OpenFailed { what: "FT_Open (the channel is already open in another program)".into(), code: FT_DEVICE_NOT_OPENED }); }
        let mut h: *mut c_void = std::ptr::null_mut();
        // SAFETY: `h` is a valid out-pointer; the index comes from the list just read.
        let st = unsafe { (api.open)(i as i32, &mut h) };
        if st != FT_OK || h.is_null() { return Err(LdrError::OpenFailed { what: "FT_Open".into(), code: st }); }
        let mut t = D2xxTransport { api, handle: h, info };
        t.configure()?;
        Ok((t, all.len()))
    }

    fn check(&self, what: &str, st: FtStatus) -> Result<(), LdrError> { if st == FT_OK { Ok(()) } else { Err(LdrError::OpenFailed { what: what.into(), code: st }) } }

    fn configure(&mut self) -> Result<(), LdrError> {
        let (a, h) = (&self.api, self.handle);
        // SAFETY: `h` is the open handle of this transport.
        unsafe {
            self.check("FT_ResetDevice", (a.reset)(h))?;
            self.check("FT_Purge", (a.purge)(h, FT_PURGE_RX | FT_PURGE_TX))?;
            self.check("FT_SetUSBParameters", (a.set_usb)(h, 65536, 65536))?;
            self.check("FT_SetTimeouts", (a.set_timeouts)(h, 3000, 3000))?;
            self.check("FT_SetLatencyTimer", (a.set_latency)(h, 1))?;
            self.check("FT_SetBitMode(reset)", (a.set_bit_mode)(h, 0x00, FT_BITMODE_RESET))?;
            self.check("FT_SetBitMode(MPSSE)", (a.set_bit_mode)(h, MPSSE_PIN_MASK, FT_BITMODE_MPSSE))?;
        }
        Ok(())
    }
}

impl Drop for D2xxTransport {
    fn drop(&mut self) {
        // drain (every close, so the error and cancel paths are covered: an early return drops the transport), purge, then leave the channel as
        // found: bit mode reset, close (the UART channel B is never touched)
        let (api, h) = (&self.api, self.handle);
        let mut write = |d: &[u8]| {
            let mut done = 0u32;
            // SAFETY: the buffer is valid for `len` bytes; the handle is open until the close below.
            let st = unsafe { (api.write)(h, d.as_ptr() as *mut c_void, d.len() as u32, &mut done) };
            st == FT_OK && done as usize == d.len()
        };
        let mut avail = || {
            let mut n = 0u32;
            // SAFETY: valid out-pointer, open handle.
            if unsafe { (api.queue)(h, &mut n) } != FT_OK { return None; }
            let mut b = vec![0u8; n as usize];
            let mut r = 0u32;
            // SAFETY: `b` holds `n` bytes.
            if n > 0 && unsafe { (api.read)(h, b.as_mut_ptr() as *mut c_void, n, &mut r) } != FT_OK { return None; }
            b.truncate(r as usize);
            Some(b)
        };
        // the drain asks with a command no FT2232 knows; what Sipeed's firmware does with it is not known, so it is not sent there
        if !is_sipeed(&self.info) { let _ = drain_with(&mut write, &mut avail, DRAIN_WAIT); }
        // SAFETY: the handle is open until the close call.
        unsafe {
            let _ = (api.purge)(h, FT_PURGE_RX | FT_PURGE_TX);
            let _ = (api.set_bit_mode)(h, 0, FT_BITMODE_RESET);
            let _ = (api.close)(h);
        }
    }
}

impl Transport for D2xxTransport {
    fn write(&mut self, data: &[u8]) -> Result<(), LdrError> {
        let mut done = 0u32;
        // SAFETY: the buffer is valid for `len` bytes; the handle is open.
        let st = unsafe { (self.api.write)(self.handle, data.as_ptr() as *mut c_void, data.len() as u32, &mut done) };
        if st != FT_OK || done as usize != data.len() { return Err(LdrError::Io { what: format!("FT_Write ({done} of {} bytes)", data.len()), code: st }); }
        Ok(())
    }
    fn read(&mut self, n: usize) -> Result<Vec<u8>, LdrError> {
        let mut buf = vec![0u8; n];
        let mut got = 0usize;
        let start = std::time::Instant::now();
        while got < n {
            let mut avail = 0u32;
            // SAFETY: valid out-pointer, open handle.
            let st = unsafe { (self.api.queue)(self.handle, &mut avail) };
            if st != FT_OK { return Err(LdrError::Io { what: "FT_GetQueueStatus".into(), code: st }); }
            if avail > 0 {
                let want = (avail as usize).min(n - got) as u32;
                let mut r = 0u32;
                // SAFETY: `buf[got..]` holds at least `want` bytes.
                let st = unsafe { (self.api.read)(self.handle, buf[got..].as_mut_ptr() as *mut c_void, want, &mut r) };
                if st != FT_OK { return Err(LdrError::Io { what: "FT_Read".into(), code: st }); }
                got += r as usize;
            } else if start.elapsed() > std::time::Duration::from_secs(3) {
                return Err(LdrError::Io { what: format!("read timed out ({got} of {n} bytes)"), code: FT_IO_ERROR });
            } else { std::thread::sleep(std::time::Duration::from_micros(200)); }
        }
        Ok(buf)
    }
    fn purge(&mut self) -> Result<(), LdrError> {
        // SAFETY: open handle.
        let st = unsafe { (self.api.purge)(self.handle, FT_PURGE_RX | FT_PURGE_TX) };
        if st == FT_OK { Ok(()) } else { Err(LdrError::Io { what: "FT_Purge".into(), code: st }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpsse_mask_is_0xfb() { assert_eq!(MPSSE_PIN_MASK, 0xFB); }

    #[test]
    fn drain_reads_until_the_echo_even_when_split_and_after_queued_bytes() {
        let mut sent = Vec::new();
        let mut chunks = std::collections::VecDeque::from(vec![vec![0x12, 0x34], vec![], vec![0x56, 0xFA], vec![0xAB], vec![0x99]]);
        let r = drain_with(&mut |d| { sent.extend_from_slice(d); true }, &mut || Some(chunks.pop_front().unwrap_or_default()), DRAIN_WAIT);
        assert_eq!(r, Drain::Echoed);
        assert_eq!(sent, [0xAB, 0x87]);
        assert_eq!(chunks.len(), 1, "stops at the echo");
    }

    #[test]
    fn drain_times_out_or_fails_without_hanging() {
        let t = std::time::Instant::now();
        assert_eq!(drain_with(&mut |_| true, &mut || Some(vec![0xFA, 0x00]), std::time::Duration::from_millis(5)), Drain::TimedOut, "a chip that keeps sending other bytes does not hold the close");
        assert_eq!(drain_with(&mut |_| true, &mut || Some(vec![]), std::time::Duration::from_millis(20)), Drain::TimedOut);
        assert_eq!(drain_with(&mut |_| false, &mut || Some(vec![]), DRAIN_WAIT), Drain::Failed);
        assert_eq!(drain_with(&mut |_| true, &mut || None, DRAIN_WAIT), Drain::Failed);
        assert!(t.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn missing_dll_is_an_error_value() {
        let e = Api::load_from("definitely-not-a-real-ftdi-library.dll").err().expect("must fail");
        assert_eq!(e.id(), "LDR-010");
        assert!(e.to_string().contains("definitely-not-a-real-ftdi-library.dll"));
        assert!(!e.hint().to_lowercase().contains("zadig") && !e.hint().to_lowercase().contains("winusb"));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn list_node_layout_matches_the_inferred_c_struct() {
        // 4 x 4 bytes + 16 + 64 = 96, then an 8-byte pointer at an 8-byte boundary: 104 (Windows x64; inferred C layout)
        assert_eq!(std::mem::size_of::<DeviceListNode>(), 104);
    }

    fn node(id: u32, serial: &str, desc: &str) -> DeviceListNode {
        let mut n = DeviceListNode::zeroed();
        n.id = id;
        n.serial[..serial.len()].copy_from_slice(serial.as_bytes());
        n.description[..desc.len()].copy_from_slice(desc.as_bytes());
        n
    }

    #[test]
    fn picks_channel_a_of_the_digilent_chip() {
        let list = [node(0x0403_6001, "AB123", "FT232R USB UART"), node(ID_FT2232H, "210292ABCDEB", "Digilent USB Device B"), node(ID_FT2232H, "210292ABCDEA", "Digilent USB Device A")];
        assert_eq!(pick_channel_a(&list), Some(2));
        assert_eq!(pick_channel_a(&list[..2]), None);
        assert_eq!(pick_channel_a(&[]), None);
        assert!(list[2].summary().contains("0403:6010"));
    }

    /// The two lists seen on the board on 2026-12-14: channel A held by another program (listed as 0000:0000 without a name) is LDR-003;
    /// channel B alone (interface 0 on WinUSB) is LDR-002 with `other_driver`; an empty list is a plain LDR-002.
    #[test]
    fn why_no_channel_a_names_busy_and_other_driver() {
        let busy = [DeviceListNode::zeroed(), node(ID_FT2232H, "210292B40646B", "Digilent USB Device B")];
        assert_eq!(why_no_channel_a(&busy).id(), "LDR-003");
        let mut open = node(ID_FT2232H, "210292B40646A", "Digilent USB Device A");
        open.flags = 1;
        assert_eq!(why_no_channel_a(&[open]).id(), "LDR-003");
        let only_b = [node(ID_FT2232H, "210292B40646B", "Digilent USB Device B")];
        assert!(matches!(why_no_channel_a(&only_b), LdrError::NoDevice { other_driver: true, .. }));
        assert!(why_no_channel_a(&only_b).hint().contains("another USB driver"));
        assert!(matches!(why_no_channel_a(&[]), LdrError::NoDevice { other_driver: false, .. }));
    }

    /// Read-only enumeration when the DLL is present. It never opens a device, never sends a command and never changes a driver, so it is
    /// safe on a PC where a board is plugged in; without the DLL the answer is the error value LDR-010.
    #[test]
    fn enumeration_on_this_pc_is_read_only_and_never_panics() {
        match Api::load() {
            Ok(api) => { let _ = api.list().expect("listing must work when the DLL loads"); }
            Err(e) => assert_eq!(e.id(), "LDR-010"),
        }
    }
}

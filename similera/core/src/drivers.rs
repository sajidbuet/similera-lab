// Copyright (c) 2026 Sajid Muhaimin Choudhury.
//! The USB-driver help topic ("Help > USB driver for the board") and the three web links it and message LDR-010 use (DEC-103, DEC-105).
//! SIMILERA never bundles, installs or rebinds a driver: this text only tells the student what to look at and where FTDI's own page is.

/// FTDI's own D2XX driver page. **UNVERIFIED: the author must verify this link in a browser** (automated fetches of ftdichip.com got HTTP 403).
pub const FTDI_DRIVER_URL: &str = "https://ftdichip.com/drivers/d2xx-drivers/";
/// Digilent's web site root only. **UNVERIFIED: no specific driver page is known; the author must verify in a browser** (automated fetches of
/// digilent.com got HTTP 403) and may replace this with the page for the board's drivers.
pub const DIGILENT_URL: &str = "https://digilent.com/";
/// Zadig's project page (read 2026-12-06, Zadig 2.9). Verified.
pub const ZADIG_URL: &str = "https://zadig.akeo.ie/";

pub const USB_HELP_TITLE: &str = "USB driver for the board";

/// One section of the help topic: a heading and paragraphs (a paragraph starting with "- " is a list item).
pub struct HelpSection { pub heading: &'static str, pub body: String }

/// The topic, in the order shown. The wording was approved by the author on 2026-12-06 (DEC-105), adjusted only where the program differs from the draft:
/// the first draft named a "Settings > Loader backend" that did not exist yet; it exists now (Settings > Tools and paths > Loader backend: Auto, FTDI driver (D2XX), openFPGALoader), so the text names it.
pub fn usb_driver_help() -> Vec<HelpSection> {
    vec![
        HelpSection { heading: "What you need", body: "The board's USB port is an FTDI chip. SIMILERA can program the board in two ways, and Settings > Tools and paths > Loader backend chooses between them:\n\
- Auto (the default) looks at what answers: a board whose JTAG interface is on FTDI's driver is reached through the FTDI driver loader, a board on a libusb-type driver through openFPGALoader.\n\
- FTDI driver (D2XX) always uses FTDI's own driver library, the one Windows or FTDI's driver installer provides. You do not need to change any driver to use it. This loader has not yet been verified on hardware: the Hardware window says so while that is true.\n\
- openFPGALoader (libusb/WinUSB) always uses the openFPGALoader tool of the bundle. It needs the board's JTAG interface (interface 0) on a libusb-type driver. See Advanced below.\n\
Choosing a backend never changes a driver.".into() },
        HelpSection { heading: "Check", body: "Plug the board in and switch it on. In Device Manager the board should appear under \"Universal Serial Bus controllers\" as \"USB Serial Converter A\" and \"USB Serial Converter B\", and a \"USB Serial Port (COM n)\" should appear under \"Ports (COM & LPT)\". The names can differ a little between Windows versions. If they do not appear, follow the steps below. Then press Detect board in the Hardware window (or run `similera-cli load --detect`) to see whether the program can open the board.".into() },
        HelpSection { heading: "Genuine chips", body: "FTDI's driver licence warns that using its driver with a chip that is not a genuine FTDI component (a counterfeit) may irretrievably damage that chip (clause 1.5). Use genuine boards.".into() },
        HelpSection { heading: "If FTDI's driver library is missing (message LDR-010)", body: format!("SIMILERA programs the board through FTDI's driver library (ftd2xx.dll). Windows normally installs it together with the board's USB driver. Try, in this order:\n\
- 1. Plug the board in with its USB cable and switch it on. With an internet connection, wait a minute or two: Windows Update may install the driver by itself. Then check again: press Detect board again in the Hardware window (or run `similera-cli load --detect` again).\n\
- 2. If it is still missing, install the driver from FTDI's own page: {FTDI_DRIVER_URL} . Digilent's page for its boards' drivers is reached from {DIGILENT_URL} . SIMILERA does not include or install these drivers; they are licensed by FTDI.\n\
- 3. If the board still cannot be opened, read the sections here and the message's explanation.") },
        HelpSection { heading: "Advanced: openFPGALoader and a libusb-type driver (Zadig)", body: format!("Only if you want the openFPGALoader backend (Settings > Tools and paths > Loader backend > openFPGALoader, or `--backend ofl` on the command line; Auto picks it by itself for a board it finds on a libusb-type driver). That tool needs the board's JTAG interface on a libusb-type driver. Zadig ({ZADIG_URL}) can install one. In Zadig select only interface 0 of the board, never the UART interface. SIMILERA does not include Zadig, does not run it and never changes drivers itself.\n\
Warning: while interface 0 is on a libusb-type driver, the FTDI driver loader cannot open the board; Auto then uses openFPGALoader.\n\
To go back to FTDI's driver: in Device Manager uninstall that device, tick \"delete the driver software for this device\", then choose \"Scan for hardware changes\". (This way back has not been tested by the SIMILERA project.)") },
    ]
}

/// The whole topic as plain text (the command line and the tests use this form).
pub fn usb_driver_help_text() -> String {
    let mut s = format!("{USB_HELP_TITLE}\n\n");
    for sec in usb_driver_help() { s.push_str(sec.heading); s.push('\n'); s.push_str(&sec.body); s.push_str("\n\n"); }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topic_has_the_approved_parts() {
        let t = usb_driver_help_text();
        for must in ["What you need", "Check", "Genuine chips", "Advanced", "USB Serial Converter A", "clause 1.5", "delete the driver software", "Scan for hardware changes", "does not include Zadig", "never changes drivers itself", "LDR-010", FTDI_DRIVER_URL, DIGILENT_URL, ZADIG_URL] {
            assert!(t.contains(must), "missing `{must}`");
        }
    }

    #[test]
    fn the_topic_names_the_real_setting_and_asks_for_no_bundled_driver() {
        let t = usb_driver_help_text().to_lowercase();
        assert!(t.contains("settings > tools and paths > loader backend"), "the help names the real setting");
        assert!(!t.contains("copy ftd2xx") && !t.contains("download zadig from simil"), "no bundling advice");
    }

    #[test]
    fn the_message_text_names_the_same_links_as_the_help() {
        // explanations.md cannot read the constants, so the test keeps the two copies equal: one link each, one place in the source.
        let e = include_str!("../explanations.md");
        let at = e.find("## LDR-010 ").expect("LDR-010 entry");
        let entry = &e[at..];
        let entry = &entry[..entry.find("\n## ").unwrap_or(entry.len())];
        assert!(entry.contains(FTDI_DRIVER_URL) && entry.contains(DIGILENT_URL), "{entry}");
        assert!(!entry.to_lowercase().contains("zadig"), "the message itself does not mention a driver rebind");
    }
}

//! Finding and opening the ENTTEC on Linux.
//!
//! Linux's built-in `ftdi_sio` driver shows the box as a serial port, so we open
//! it with the `serialport` crate instead of libftdi. The settings match what
//! QLC+ uses (250000 baud, 8 data bits, 2 stop bits, no flow control, RTS
//! cleared). The Pro does its own DMX timing, so the baud rate is not critical.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serialport::{ClearBuffer, DataBits, FlowControl, Parity, SerialPort, StopBits};

/// Where udev puts stable names for USB serial devices.
pub const BY_ID_DIR: &str = "/dev/serial/by-id";

/// Where Linux lists every USB device, whether or not a driver has it.
pub const USB_DEVICES_DIR: &str = "/sys/bus/usb/devices";

/// Finds ENTTEC boxes by their stable `/dev/serial/by-id/...` name.
///
/// Use these names rather than `/dev/ttyUSB0`, which can change after a replug.
pub fn find_enttec() -> Vec<PathBuf> {
    find_enttec_in(Path::new(BY_ID_DIR))
}

/// Same as [`find_enttec`], but looks in a given folder (for tests).
pub fn find_enttec_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| looks_like_enttec(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

fn looks_like_enttec(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.contains("ENTTEC") || n.contains("DMX_USB_PRO")
}

/// Whether an ENTTEC is plugged in at all, serial port or not.
///
/// QLC+ (through libftdi) unhooks Linux's serial driver while it has the box,
/// so the box drops out of [`BY_ID_DIR`] but stays in [`USB_DEVICES_DIR`]. That
/// lets us say "something else has it" instead of "not found".
pub fn enttec_plugged_in() -> bool {
    enttec_plugged_in_at(Path::new(USB_DEVICES_DIR))
}

/// Same as [`enttec_plugged_in`], but looks in a given folder (for tests).
pub fn enttec_plugged_in_at(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let read = |dev: &Path, name: &str| {
        std::fs::read_to_string(dev.join(name))
            .map(|s| s.trim().to_ascii_uppercase())
            .unwrap_or_default()
    };
    entries.filter_map(|e| e.ok()).any(|e| {
        let dev = e.path();
        read(&dev, "idVendor") == "0403"
            && (read(&dev, "manufacturer").contains("ENTTEC")
                || read(&dev, "product").contains("DMX USB PRO"))
    })
}

/// Why the box couldn't be opened, in terms a person can act on.
#[derive(Debug)]
pub enum OpenError {
    /// No ENTTEC was found, or the path doesn't exist.
    Missing { path: Option<PathBuf> },
    /// Another program has the port open.
    Busy { path: PathBuf },
    /// The box is plugged in, but another program unhooked its serial port
    /// (libftdi programs such as QLC+ do this while they have it).
    Taken,
    /// The user isn't allowed to open serial ports yet.
    Permission { path: PathBuf },
    /// Anything else, with the system's own message.
    Other { path: PathBuf, message: String },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Missing { path: None } => write!(
                f,
                "No ENTTEC found in {BY_ID_DIR}. Check the USB cable, then run `ls {BY_ID_DIR}` to see what Linux sees."
            ),
            OpenError::Missing { path: Some(p) } => write!(
                f,
                "{} doesn't exist. The box may be unplugged, or the name changed.",
                p.display()
            ),
            OpenError::Busy { path } => write!(
                f,
                "{} is busy: another program is using it. Close that program and try again.",
                path.display()
            ),
            OpenError::Taken => write!(
                f,
                "The ENTTEC is plugged in, but another program is using it. \
                 Close that program, then unplug the box and plug it back in."
            ),
            OpenError::Permission { path } => write!(
                f,
                "Not allowed to open {}. Cuelight's install adds a rule that lets you use the box; \
                 if it was just installed, unplug the box and plug it back in. \
                 If this is a remote login, add yourself to the `uucp` group \
                 (`dialout` on Debian or Ubuntu) instead.",
                path.display()
            ),
            OpenError::Other { path, message } => {
                write!(f, "Couldn't open {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for OpenError {}

impl OpenError {
    fn from_serial(path: &Path, e: serialport::Error) -> Self {
        use serialport::ErrorKind as K;
        let path = path.to_path_buf();
        match e.kind() {
            // serialport reports EBUSY at open (another program holds the port) as NoDevice.
            K::NoDevice => OpenError::Busy { path },
            K::Io(io::ErrorKind::NotFound) => OpenError::Missing { path: Some(path) },
            K::Io(io::ErrorKind::PermissionDenied) => OpenError::Permission { path },
            _ => OpenError::Other {
                path,
                message: e.to_string(),
            },
        }
    }
}

/// Opens the ENTTEC at `path`, or the first one found if `path` is `None`.
pub fn open_enttec(path: Option<&Path>) -> Result<(PathBuf, Box<dyn SerialPort>), OpenError> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => match find_enttec().into_iter().next() {
            Some(p) => p,
            None if enttec_plugged_in() => return Err(OpenError::Taken),
            None => return Err(OpenError::Missing { path: None }),
        },
    };

    let path_str = path.to_string_lossy().into_owned();
    let mut port = serialport::new(path_str, 250_000)
        .data_bits(DataBits::Eight)
        .stop_bits(StopBits::Two)
        .parity(Parity::None)
        .flow_control(FlowControl::None)
        .timeout(Duration::from_millis(500))
        .open()
        .map_err(|e| OpenError::from_serial(&path, e))?;

    // Same as QLC+: RTS cleared, buffers flushed. Not fatal if a driver refuses.
    let _ = port.write_request_to_send(false);
    let _ = port.clear(ClearBuffer::All);

    Ok((path, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_enttec_names() {
        assert!(looks_like_enttec(
            "usb-ENTTEC_DMX_USB_PRO_EN123456-if00-port0"
        ));
        assert!(looks_like_enttec("usb-FTDI_DMX_USB_PRO_EN99-if00-port0"));
        assert!(!looks_like_enttec("usb-Arduino_Uno_1234-if00"));
    }

    #[test]
    fn finds_enttec_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("dmx-find-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("usb-Arduino_Uno-if00"), b"").unwrap();
        std::fs::write(dir.join("usb-ENTTEC_DMX_USB_PRO_EN1-if00-port0"), b"").unwrap();
        let found = find_enttec_in(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("usb-ENTTEC_DMX_USB_PRO_EN1-if00-port0"));
    }

    fn fake_usb_device(root: &Path, name: &str, files: &[(&str, &str)]) {
        let dev = root.join(name);
        std::fs::create_dir_all(&dev).unwrap();
        for (file, text) in files {
            std::fs::write(dev.join(file), format!("{text}\n")).unwrap();
        }
    }

    #[test]
    fn sees_an_enttec_with_no_serial_port() {
        let root = std::env::temp_dir().join(format!("dmx-usb-{}", std::process::id()));
        fake_usb_device(&root, "usb3", &[("idVendor", "1d6b")]);
        fake_usb_device(
            &root,
            "3-1",
            &[("idVendor", "0403"), ("product", "FT232R USB UART")],
        );
        assert!(
            !enttec_plugged_in_at(&root),
            "a plain FTDI cable isn't an ENTTEC"
        );

        fake_usb_device(
            &root,
            "3-2",
            &[
                ("idVendor", "0403"),
                ("manufacturer", "ENTTEC"),
                ("product", "DMX USB PRO"),
            ],
        );
        assert!(enttec_plugged_in_at(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_usb_folder_sees_nothing() {
        assert!(!enttec_plugged_in_at(Path::new("/definitely/not/here")));
    }

    #[test]
    fn missing_folder_finds_nothing() {
        assert!(find_enttec_in(Path::new("/definitely/not/here")).is_empty());
    }

    #[test]
    fn opening_a_missing_path_says_missing() {
        let err = open_enttec(Some(Path::new("/dev/serial/by-id/not-a-real-box")))
            .err()
            .unwrap();
        assert!(
            matches!(err, OpenError::Missing { path: Some(_) }),
            "{err:?}"
        );
    }
}

//! The ENTTEC DMX USB Pro message format.
//!
//! The Pro does its own DMX timing, so the app only has to send one framed
//! message per update. Layout taken from QLC+
//! (`plugins/dmxusb/src/enttecdmxusbpro.cpp`, Apache 2.0):
//!
//! | byte(s) | value                              |
//! |---------|------------------------------------|
//! | 0       | `0x7E` start of message            |
//! | 1       | `0x06` label: send DMX             |
//! | 2, 3    | data length, low byte then high    |
//! | 4       | `0x00` DMX start code              |
//! | 5..517  | the 512 channel values             |
//! | 517     | `0xE7` end of message              |

use std::io::{self, Write};

/// Number of channels in one DMX universe.
pub const UNIVERSE_SIZE: usize = 512;

/// Start-of-message byte.
pub const SOM: u8 = 0x7E;
/// End-of-message byte.
pub const EOM: u8 = 0xE7;
/// Label for "output this DMX packet".
pub const LABEL_SEND_DMX: u8 = 0x06;
/// DMX start code for ordinary dimmer data.
pub const START_CODE: u8 = 0x00;

/// Size of a full send-DMX message: 4 header bytes, start code, 512 values, end byte.
pub const FRAME_LEN: usize = 4 + 1 + UNIVERSE_SIZE + 1;

/// One universe of channel values. Index 0 is DMX channel 1.
pub type Universe = [u8; UNIVERSE_SIZE];

/// Builds the send-DMX message for a full universe.
pub fn frame(universe: &Universe) -> [u8; FRAME_LEN] {
    let data_len = (UNIVERSE_SIZE + 1) as u16; // start code + values
    let mut out = [0u8; FRAME_LEN];
    out[0] = SOM;
    out[1] = LABEL_SEND_DMX;
    out[2] = (data_len & 0xFF) as u8;
    out[3] = (data_len >> 8) as u8;
    out[4] = START_CODE;
    out[5..5 + UNIVERSE_SIZE].copy_from_slice(universe);
    out[FRAME_LEN - 1] = EOM;
    out
}

/// Writes one send-DMX message to any writer: a serial port, or a `Vec<u8>` in tests.
pub fn write_frame<W: Write + ?Sized>(w: &mut W, universe: &Universe) -> io::Result<()> {
    w.write_all(&frame(universe))?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_518_bytes() {
        assert_eq!(FRAME_LEN, 518);
    }

    #[test]
    fn header_and_footer_match_qlc_plus() {
        let f = frame(&[0; UNIVERSE_SIZE]);
        // 513 = 0x0201, sent low byte first.
        assert_eq!(&f[..5], &[0x7E, 0x06, 0x01, 0x02, 0x00]);
        assert_eq!(f[517], 0xE7);
    }

    #[test]
    fn channel_one_is_right_after_the_start_code() {
        let mut u = [0; UNIVERSE_SIZE];
        u[0] = 255; // channel 1
        u[10] = 128; // channel 11
        u[511] = 7; // channel 512
        let f = frame(&u);
        assert_eq!(f[5], 255);
        assert_eq!(f[15], 128);
        assert_eq!(f[516], 7);
    }

    #[test]
    fn golden_bytes_written_to_a_fake_port() {
        let mut u = [0; UNIVERSE_SIZE];
        for (i, v) in u.iter_mut().enumerate() {
            *v = (i % 256) as u8;
        }
        let mut port: Vec<u8> = Vec::new();
        write_frame(&mut port, &u).unwrap();

        let mut expected = vec![0x7E, 0x06, 0x01, 0x02, 0x00];
        expected.extend((0..512).map(|i| (i % 256) as u8));
        expected.push(0xE7);
        assert_eq!(port, expected);
    }
}

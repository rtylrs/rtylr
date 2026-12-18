//! ESC/POS byte constants and small helpers.
//!
//! Centralizes every ESC/POS escape sequence used by receipt, drawer,
//! and health-probe code paths. Anything that writes raw thermal-printer
//! bytes should pull constants from here, never inline them.

pub const INIT: &[u8] = &[0x1B, 0x40];
pub const CUT: &[u8] = &[0x1D, 0x56, 0x41, 0x03]; // partial cut
pub const FEED_4: &[u8] = &[0x1B, 0x64, 0x04]; // feed 4 lines
pub const LF: &[u8] = &[0x0A];

pub const BOLD_ON: &[u8] = &[0x1B, 0x45, 0x01];
pub const BOLD_OFF: &[u8] = &[0x1B, 0x45, 0x00];

pub const ALIGN_LEFT: &[u8] = &[0x1B, 0x61, 0x00];
pub const ALIGN_CENTER: &[u8] = &[0x1B, 0x61, 0x01];
#[allow(dead_code)]
pub const ALIGN_RIGHT: &[u8] = &[0x1B, 0x61, 0x02];

pub const SIZE_DOUBLE: &[u8] = &[0x1B, 0x21, 0x30];
pub const SIZE_NORMAL: &[u8] = &[0x1B, 0x21, 0x00];

/// GS ! - character size: double width and height, and back to 1x.
pub const CHAR_SIZE_2X: &[u8] = &[0x1D, 0x21, 0x11];
pub const CHAR_SIZE_1X: &[u8] = &[0x1D, 0x21, 0x00];

/// ESC M - font B (smaller) and back to font A.
pub const FONT_B: &[u8] = &[0x1B, 0x4D, 0x01];
pub const FONT_A: &[u8] = &[0x1B, 0x4D, 0x00];

/// GS ( k QR code, model 2, error correction M.
pub const QR_SELECT_MODEL_2: &[u8] = &[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00];
pub const QR_ERROR_CORRECTION_M: &[u8] = &[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31];
pub const QR_PRINT: &[u8] = &[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30];
/// Dots per QR module. 6 keeps a ~60-byte URL near 25 mm wide at 203 dpi.
pub const QR_MODULE_SIZE: u8 = 6;
/// The store command's 2-byte length counts the data plus 3 bytes (cn, fn, m).
pub const QR_MAX_DATA_LEN: usize = 0xFFFF - 3;

pub const DRAWER_PIN2: &[u8] = &[0x1B, 0x70, 0x00, 0x19, 0xFA];
pub const DRAWER_PIN5: &[u8] = &[0x1B, 0x70, 0x01, 0x19, 0xFA];

/// ESC/POS DLE EOT 1 - real-time status transmission request.
/// A conforming printer responds with a 1-byte status packet within ~100 ms.
pub const STATUS_REQUEST: &[u8] = &[0x10, 0x04, 0x01];

/// Form feed: signals "end of ticket" to most network KDS displays.
pub const FORM_FEED: u8 = 0x0C;

/// Select the drawer-kick byte sequence for a given pin (2 or 5).
pub fn drawer_bytes(pin: u8) -> &'static [u8] {
    if pin == 5 {
        DRAWER_PIN5
    } else {
        DRAWER_PIN2
    }
}

/// Appends a model 2 QR symbol for `data`: select model, module size, error
/// correction M, store the data, print. Callers validate the length first;
/// data longer than [`QR_MAX_DATA_LEN`] is not written.
pub fn write_qr_code(buf: &mut Vec<u8>, data: &[u8]) {
    if data.is_empty() || data.len() > QR_MAX_DATA_LEN {
        return;
    }
    let [len_lo, len_hi] = ((data.len() + 3) as u16).to_le_bytes();
    buf.extend_from_slice(QR_SELECT_MODEL_2);
    buf.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, QR_MODULE_SIZE]);
    buf.extend_from_slice(QR_ERROR_CORRECTION_M);
    buf.extend_from_slice(&[0x1D, 0x28, 0x6B, len_lo, len_hi, 0x31, 0x50, 0x30]);
    buf.extend_from_slice(data);
    buf.extend_from_slice(QR_PRINT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin2_drawer_sequence() {
        assert_eq!(drawer_bytes(2), &[0x1B, 0x70, 0x00, 0x19, 0xFA]);
    }

    #[test]
    fn pin5_drawer_sequence() {
        assert_eq!(drawer_bytes(5), &[0x1B, 0x70, 0x01, 0x19, 0xFA]);
    }

    #[test]
    fn invalid_pin_falls_back_to_pin2() {
        // Anything not exactly 5 maps to pin 2 - this is the documented behavior
        // for the higher-level validation layer (see validation::drawer).
        assert_eq!(drawer_bytes(0), DRAWER_PIN2);
        assert_eq!(drawer_bytes(99), DRAWER_PIN2);
    }

    #[test]
    fn qr_code_is_the_model_2_gs_k_sequence() {
        let mut buf = Vec::new();
        write_qr_code(&mut buf, b"https://r.io/t/a");
        let mut expected = vec![
            0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00, // model 2
            0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, 0x06, // module size 6
            0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31, // error correction M
            0x1D, 0x28, 0x6B, 0x13, 0x00, 0x31, 0x50, 0x30, // store 16 + 3 bytes
        ];
        expected.extend_from_slice(b"https://r.io/t/a");
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30]); // print
        assert_eq!(buf, expected);
    }

    #[test]
    fn qr_store_length_carries_into_the_high_byte() {
        let mut buf = Vec::new();
        write_qr_code(&mut buf, &[b'a'; 300]);
        let store = &buf[25..33];
        assert_eq!(store, &[0x1D, 0x28, 0x6B, 0x2F, 0x01, 0x31, 0x50, 0x30]); // 303 = 0x012F
    }

    #[test]
    fn qr_code_writes_nothing_for_empty_data() {
        let mut buf = Vec::new();
        write_qr_code(&mut buf, b"");
        assert!(buf.is_empty());
    }
}

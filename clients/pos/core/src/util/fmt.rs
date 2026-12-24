//! Text-row formatting used by the ESC/POS receipt builder.

pub const RECEIPT_WIDTH: usize = 42;

/// Render `label ... value` padded to `width`, followed by a newline byte.
///
/// Writes directly into the output buffer - no intermediate `String`s
/// (`format!` + `" ".repeat` allocated twice per row on every receipt).
pub fn write_row(buf: &mut Vec<u8>, label: &str, value: &str, width: usize) {
    buf.extend_from_slice(label.as_bytes());
    let used = label.len() + value.len();
    if used < width {
        buf.resize(buf.len() + (width - used), b' ');
    }
    buf.extend_from_slice(value.as_bytes());
    buf.push(0x0A);
}

/// Left/right justified pair (no trailing newline) written straight into
/// `buf` - same allocation-free pattern as [`write_row`] for callers that
/// wrap the row in printer control bytes.
pub fn write_padded_pair(buf: &mut Vec<u8>, left: &str, right: &str, width: usize) {
    buf.extend_from_slice(left.as_bytes());
    let used = left.len() + right.len();
    if used < width {
        buf.resize(buf.len() + (width - used), b' ');
    }
    buf.extend_from_slice(right.as_bytes());
}

/// Break text into lines of at most `width` characters, between words where it
/// can. Line breaks in the text are kept, blank lines are not.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let mut rest: Vec<char> = word.chars().collect();
            if used > 0 && used + 1 + rest.len() > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            while rest.len() > width {
                lines.push(rest.drain(..width).collect());
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            used += rest.len();
            line.extend(rest);
        }
        if used > 0 {
            lines.push(line);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_pads_to_width_and_ends_with_lf() {
        let mut buf = Vec::new();
        write_row(&mut buf, "A", "B", 10);
        assert_eq!(buf.len(), 11);
        assert_eq!(buf[0], b'A');
        assert_eq!(buf[9], b'B');
        assert_eq!(buf[10], 0x0A);
    }

    #[test]
    fn row_clamps_overflow_to_zero_gap() {
        let mut buf = Vec::new();
        write_row(&mut buf, "longlabel", "longvalue", 5);
        // No panic, no negative - gap is saturated to zero
        assert!(buf.ends_with(&[0x0A]));
    }

    #[test]
    fn wraps_between_words_and_keeps_line_breaks() {
        assert_eq!(wrap_text("no nuts please\n\nthanks", 8), ["no nuts", "please", "thanks"]);
        assert_eq!(wrap_text("exactly8 ok", 8), ["exactly8", "ok"]);
        assert_eq!(wrap_text("بدون مكسرات", 6), ["بدون", "مكسرات"]);
    }

    #[test]
    fn cuts_a_word_longer_than_the_line() {
        assert_eq!(wrap_text("a 0123456789 b", 4), ["a", "0123", "4567", "89 b"]);
    }
}

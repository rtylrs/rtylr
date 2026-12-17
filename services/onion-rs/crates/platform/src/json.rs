use serde::Serialize;

/// Encodes JSON the way Go's encoding/json does for API responses: compact JSON,
/// HTML-sensitive characters escaped, and one trailing newline.
pub fn encode_go_json<T: Serialize>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let raw = serde_json::to_vec(value)?;
    let mut out = Vec::with_capacity(raw.len() + 1);
    let mut index = 0;
    while index < raw.len() {
        match raw[index] {
            b'<' => {
                out.extend_from_slice(b"\\u003c");
                index += 1;
            }
            b'>' => {
                out.extend_from_slice(b"\\u003e");
                index += 1;
            }
            b'&' => {
                out.extend_from_slice(b"\\u0026");
                index += 1;
            }
            0xE2 if raw.get(index + 1) == Some(&0x80)
                && matches!(raw.get(index + 2), Some(0xA8) | Some(0xA9)) =>
            {
                if raw[index + 2] == 0xA8 {
                    out.extend_from_slice(b"\\u2028");
                } else {
                    out.extend_from_slice(b"\\u2029");
                }
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    out.push(b'\n');
    Ok(out)
}

/// Serializes a float the way Go's encoding/json does for whole values.
pub struct GoFloat(pub f64);

impl Serialize for GoFloat {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if self.0.is_finite() && self.0.fract() == 0.0 && self.0.abs() < 1e15 {
            return serializer.serialize_i64(self.0 as i64);
        }
        serializer.serialize_f64(self.0)
    }
}

use serde::Serialize;

/// Encodes JSON in the legacy wire format for API responses: compact JSON,
/// HTML-sensitive characters escaped, legacy float formatting, and one trailing newline.
pub fn encode_go_json<T: Serialize>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let raw = serde_json::to_vec(value)?;
    let raw = normalize_json_numbers(&raw);
    encode_go_json_bytes(&raw)
}

/// Encodes JSON with the legacy string escaping and trailing newline while preserving
/// numeric tokens serialized by custom `Serialize` implementations.
pub fn encode_go_json_preserving_numbers<T: Serialize>(
    value: &T,
) -> Result<Vec<u8>, serde_json::Error> {
    let raw = serde_json::to_vec(value)?;
    encode_go_json_bytes(&raw)
}

fn encode_go_json_bytes(raw: &[u8]) -> Result<Vec<u8>, serde_json::Error> {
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

fn format_go_float(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    let abs = value.abs();
    if !(1e-6..1e21).contains(&abs) {
        let formatted = format!("{value:e}");
        let (mantissa, exponent) = formatted
            .split_once('e')
            .unwrap_or((formatted.as_str(), "0"));
        let exponent_value: i32 = exponent.parse().unwrap_or(0);
        return format!("{mantissa}e{exponent_value:+}");
    }
    format!("{value}")
}

fn normalize_json_numbers(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < raw.len() {
        let byte = raw[index];
        if in_string {
            out.push(byte);
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            out.push(byte);
            index += 1;
            continue;
        }
        if byte == b'-' || byte.is_ascii_digit() {
            let start = index;
            index += 1;
            while index < raw.len()
                && matches!(raw[index], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
            {
                index += 1;
            }
            let token = std::str::from_utf8(&raw[start..index]).unwrap_or("");
            let is_float = token.contains('.') || token.contains('e') || token.contains('E');
            if is_float {
                if let Ok(value) = token.parse::<f64>() {
                    out.extend_from_slice(format_go_float(value).as_bytes());
                    continue;
                }
            }
            out.extend_from_slice(&raw[start..index]);
            continue;
        }
        out.push(byte);
        index += 1;
    }
    out
}

/// Serializes a float the way the legacy wire encoder does for whole values.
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

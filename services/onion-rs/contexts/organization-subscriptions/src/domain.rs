pub fn allowed_webhook_event_type(event_type: &str) -> bool {
    matches!(
        event_type,
        "subscription.created"
            | "subscription.updated"
            | "subscription.activated"
            | "subscription.cancelled"
            | "subscription.paused"
    )
}

pub fn map_paddle_status(paddle_status: &str) -> Option<&'static str> {
    match paddle_status {
        "active" => Some("active"),
        "trialing" => Some("trial"),
        "past_due" => Some("past_due"),
        "canceled" | "paused" => Some("cancelled"),
        "expired" => Some("expired"),
        _ => None,
    }
}

/// Mirrors Go's fmt.Sscanf(raw, "%d", &value) acceptance of a leading sign and
/// whitespace followed by digits, stopping at the first non-digit.
pub fn scan_i64(raw: &str) -> Option<i64> {
    let trimmed = raw.trim_start();
    let bytes = trimmed.as_bytes();
    let mut index = 0;
    let mut negative = false;
    if let Some(&byte) = bytes.first() {
        if byte == b'-' || byte == b'+' {
            negative = byte == b'-';
            index = 1;
        }
    }
    let start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == start {
        return None;
    }
    let digits = &trimmed[start..index];
    let value = digits.parse::<i64>().ok()?;
    Some(if negative { -value } else { value })
}

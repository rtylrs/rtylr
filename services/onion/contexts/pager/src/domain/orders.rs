use onion_pos_orders::domain::Snapshot;

pub fn stage(order: &Snapshot) -> &'static str {
    match order.status.as_str() {
        "cancelled" | "voided" | "refunded" => "cancelled",
        "served" => "collected",
        "confirmed" => "confirmed",
        "preparing" => "preparing",
        "pending" => "pending",
        "ready" => "ready",
        "paid" => {
            let live: Vec<_> = order
                .item_statuses
                .iter()
                .map(String::as_str)
                .filter(|s| *s != "cancelled")
                .collect();
            if live.is_empty() {
                return "";
            }
            if live.iter().all(|s| *s == "served") {
                "collected"
            } else if live.iter().all(|s| matches!(*s, "ready" | "served")) {
                "ready"
            } else if live
                .iter()
                .any(|s| matches!(*s, "ready" | "served" | "preparing"))
            {
                "preparing"
            } else {
                ""
            }
        }
        _ => "",
    }
}

pub fn status(stage: &str) -> &'static str {
    match stage {
        "ready" => "ready",
        "collected" => "collected",
        "cancelled" => "cancelled",
        _ => "waiting",
    }
}

pub fn short_number(number: &str) -> String {
    let number = number.trim();
    let prefix = number.trim_end_matches(|c: char| c.is_ascii_digit());
    if prefix.is_empty() || prefix == number || prefix.ends_with(|c: char| c.is_alphabetic()) {
        return number.chars().take(40).collect();
    }
    let suffix = number[prefix.len()..].trim_start_matches('0');
    if suffix.is_empty() {
        "0".into()
    } else {
        suffix.into()
    }
}

pub fn estimate(base: i64, capacity: i64, load: &[i64], busy: i64) -> i64 {
    if base <= 0 {
        return 0;
    }
    let mut slot = base / 15;
    while capacity > 0 && load.get(slot as usize).is_some_and(|n| *n >= capacity) {
        slot += 1
    }
    (base.max(slot * 15) + busy).min(120)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_full_slots_before_adding_busy_minutes() {
        assert_eq!(estimate(17, 2, &[0, 2, 3, 1], 10), 55);
        assert_eq!(estimate(0, 2, &[2], 15), 0);
        assert_eq!(estimate(119, 2, &[2; 8], 20), 120);
    }
    #[test]
    fn receipt_suffixes_preserve_alphanumeric_codes() {
        assert_eq!(short_number("ORD-20261001-0042"), "42");
        assert_eq!(short_number("B0042"), "B0042");
    }
}

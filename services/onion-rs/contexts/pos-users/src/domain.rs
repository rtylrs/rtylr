use onion_pos_manager::domain::validate_pin;

pub enum Failure {
    Invalid,
    WeakPin,
    User,
    Location,
    Storage,
}
pub fn check_pin(pin: &str) -> Result<(), Failure> {
    validate_pin(pin).map_err(|_| Failure::WeakPin)?;
    if pin.len() > 72 {
        return Err(Failure::Storage);
    }
    Ok(())
}

pub struct Cashier {
    pub user: i64,
    pub location: i64,
    pub name: String,
    pub hourly_rate: f64,
}

pub fn staff_page(page: i32, size: i32) -> (i64, i64) {
    let limit = if (1..=200).contains(&size) { size } else { 200 };
    let page = page.clamp(1, i32::MAX / limit);
    (limit.into(), ((page - 1) * limit).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staff_pages_use_safe_offsets_and_default_invalid_sizes() {
        assert_eq!(staff_page(-1, 0), (200, 0));
        assert_eq!(staff_page(3, 201), (200, 400));
        assert_eq!(staff_page(2, 40), (40, 40));
        assert_eq!(staff_page(i32::MAX, 200), (200, 2147483400));
    }
    #[test]
    fn roster_pin_policy_accepts_ascii_digits_only() {
        assert!(check_pin(" 123456 ").is_ok());
        assert!(check_pin("12345").is_err());
        assert!(check_pin("1234567890123").is_err());
        assert!(check_pin("１２３４５６").is_err());
    }
}

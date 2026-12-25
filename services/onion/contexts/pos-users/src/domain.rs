pub mod history;

use onion_pos_manager::domain::validate_pin;

pub enum Failure {
    NotAssigned,
    /// The PIN was right but the employee may not run the till here.
    NotAssignedHere,
    Forbidden,
    AlreadySet,
    Credentials,
    /// The PIN was compared and is not the employee's.
    WrongPin,
    /// The PIN was not looked at: too many wrong ones came before it.
    Locked(Lockout),
    Terminal,
    SignIn,
    Invalid,
    WeakPin,
    User,
    Location,
    Storage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lockout {
    pub failures: i32,
    pub last_failure: i64,
}
#[derive(Clone, Copy)]
pub struct Operator {
    pub business: i64,
    pub location: i64,
    pub user: i64,
}
impl Operator {
    pub fn locked(failures: i32, last: i64, now: i64) -> bool {
        let delay = onion_pos_manager::domain::pin_backoff(failures).num_seconds();
        delay > 0 && now < last.saturating_add(delay)
    }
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
    onion_pos_orders::domain::register_page(page, size, 200)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lockout_accepts_the_first_instant_after_backoff() {
        for (failures, seconds) in [(2, 2), (3, 4), (4, 8), (5, 900), (9, 900)] {
            assert!(Operator::locked(failures, 100, 99 + seconds));
            assert!(!Operator::locked(failures, 100, 100 + seconds));
        }
        assert!(!Operator::locked(1, 100, 100));
    }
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

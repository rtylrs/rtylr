pub struct Venue {
    pub business: i64,
    pub name: String,
    pub logo_url: String,
    pub enabled: bool,
    pub customer_numbers: bool,
}

pub enum PagerError {
    NotOrder,
    CounterOff,
    InvalidOrderStatus,
    OrderMissing,
    OrderRefused,
    InvalidTransition,
    InvalidPush,
    TooManyPushes,
    TicketNotFound,
    JoinOff,
    InvalidLabel,
    LabelTaken,
    TypeNumber,
    TooManyOpen,
    VenueNotFound,
    Forbidden,
    InvalidBusyMode,
    InvalidLabelMode,
    InvalidPrep,
    InvalidRingtone,
    InvalidOrderTypes,
    InvalidCapacity,
    InvalidReview,
    Internal,
}

pub struct Scan {
    pub code: String,
    pub token: String,
}

impl Scan {
    pub fn numbered(raw: &str) -> Result<Self, PagerError> {
        Self::new(Self::number(raw)?)
    }
    fn number(raw: &str) -> Result<String, PagerError> {
        let mut number = String::new();
        for c in raw.trim().chars() {
            if number.len() == 12 {
                return Err(PagerError::InvalidLabel);
            }
            number.push(match c {
                '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
                '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
                _ if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
                _ => return Err(PagerError::InvalidLabel),
            });
        }
        if !number.bytes().any(|b| b.is_ascii_digit()) {
            return Err(PagerError::InvalidLabel);
        }
        Ok(number)
    }
    pub fn draw(used: Vec<String>) -> Result<Self, PagerError> {
        use rand::{rngs::OsRng, seq::IteratorRandom};
        if used.len() >= 200 {
            return Err(PagerError::TooManyOpen);
        }
        let used: std::collections::HashSet<_> = used.into_iter().collect();
        let code = (100..=999)
            .map(|n| n.to_string())
            .filter(|s| !used.contains(s))
            .choose(&mut OsRng)
            .ok_or(PagerError::TooManyOpen)?;
        Self::new(code)
    }
    fn new(code: String) -> Result<Self, PagerError> {
        Ok(Self {
            code,
            token: Self::token()?,
        })
    }
    pub fn token() -> Result<String, PagerError> {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        use rand::{rngs::OsRng, RngCore};
        let mut raw = [0u8; 24];
        OsRng
            .try_fill_bytes(&mut raw)
            .map_err(|_| PagerError::Internal)?;
        Ok(URL_SAFE_NO_PAD.encode(raw))
    }
}

pub fn label(raw: &str, mode: &str) -> Result<(String, &'static str), PagerError> {
    if mode != "name" {
        match Scan::number(raw) {
            Ok(number) => return Ok((number, "number")),
            Err(e) if mode == "number" => return Err(e),
            _ => {}
        }
    }
    if raw.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err(PagerError::InvalidLabel);
    }
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 40 {
        return Err(PagerError::InvalidLabel);
    }
    Ok((name, "name"))
}

pub struct Settings {
    pub enabled: bool,
    pub label_mode: String,
    pub review_url: String,
    pub prep_minutes: i16,
    pub customer_numbers: bool,
    pub ringtone: String,
    pub menu_orders: bool,
    pub menu_order_types: Vec<String>,
    pub counter_orders: bool,
    pub orders_per_15min: i16,
    pub busy_extra_minutes: i16,
    pub busy_until: Option<chrono::NaiveDateTime>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            label_mode: "either".into(),
            review_url: String::new(),
            prep_minutes: 0,
            customer_numbers: false,
            ringtone: "bell".into(),
            menu_orders: true,
            menu_order_types: vec!["self_service".into(), "pickup".into()],
            counter_orders: true,
            orders_per_15min: 0,
            busy_extra_minutes: 0,
            busy_until: None,
        }
    }
}

impl Settings {
    pub fn apply(
        &mut self,
        patch: voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest,
        now: chrono::NaiveDateTime,
    ) -> Result<(), PagerError> {
        if let Some(mode) = patch.label_mode {
            if !matches!(mode.as_str(), "number" | "name" | "either") {
                return Err(PagerError::InvalidLabelMode);
            }
            self.label_mode = mode;
        }
        if let Some(prep) = patch.prep_minutes {
            if !(0..=120).contains(&prep) {
                return Err(PagerError::InvalidPrep);
            }
            self.prep_minutes = prep as i16;
        }
        if let Some(sound) = patch.ringtone {
            if !matches!(
                sound.as_str(),
                "bell" | "chime" | "marimba" | "ring" | "beep"
            ) {
                return Err(PagerError::InvalidRingtone);
            }
            self.ringtone = sound;
        }
        if let Some(types) = patch.menu_order_types {
            self.menu_order_types =
                menu_order_types(&types).ok_or(PagerError::InvalidOrderTypes)?;
        }
        if let Some(capacity) = patch.orders_per_15min {
            if !(0..=50).contains(&capacity) {
                return Err(PagerError::InvalidCapacity);
            }
            self.orders_per_15min = capacity as i16;
        }
        if let Some(extra) = patch.busy_extra_minutes {
            self.set_busy(extra, patch.busy_for_minutes, now)?;
        }
        if let Some(url) = patch.review_url {
            let link = url.trim();
            if !link.is_empty() {
                let (_, rest) = link.split_once("://").ok_or(PagerError::InvalidReview)?;
                let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
                if link.len() > 500
                    || host.is_empty()
                    || host.contains('@')
                    || link.contains(['\n', '\r', '\t', '\\'])
                    || !url::Url::parse(link).is_ok_and(|u| {
                        u.scheme() == "https"
                            && u.has_host()
                            && u.username().is_empty()
                            && u.password().is_none()
                    })
                {
                    return Err(PagerError::InvalidReview);
                }
            }
            self.review_url = link.to_owned();
        }
        self.enabled = patch.enabled.unwrap_or(self.enabled);
        self.customer_numbers = patch.customer_numbers.unwrap_or(self.customer_numbers);
        self.menu_orders = patch.menu_orders.unwrap_or(self.menu_orders);
        self.counter_orders = patch.counter_orders.unwrap_or(self.counter_orders);
        Ok(())
    }
    pub fn set_busy(
        &mut self,
        extra: i32,
        duration: Option<i32>,
        now: chrono::NaiveDateTime,
    ) -> Result<(), PagerError> {
        self.busy_until = match (extra, duration) {
            (0, _) => None,
            (10 | 15 | 20, Some(minutes @ (15 | 30 | 60))) => {
                Some(now + chrono::Duration::minutes(minutes.into()))
            }
            _ => return Err(PagerError::InvalidBusyMode),
        };
        self.busy_extra_minutes = extra as i16;
        Ok(())
    }
    pub fn clear_inactive_busy_mode(&mut self, now: chrono::NaiveDateTime) {
        if self.busy_extra_minutes <= 0 || !self.busy_until.is_some_and(|until| now < until) {
            self.busy_extra_minutes = 0;
            self.busy_until = None;
        }
    }
}

pub fn menu_order_types(raw: &str) -> Option<Vec<String>> {
    let mut modes = Vec::new();
    for mode in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !matches!(mode, "self_service" | "pickup" | "dine_in") {
            return None;
        }
        if !modes.iter().any(|item| item == mode) {
            modes.push(mode.to_owned());
        }
    }
    Some(modes)
}
pub mod orders;
pub mod stats;
pub mod ticket;

#[cfg(test)]
mod tests {
    #[test]
    fn receipt_numbers_normalize_both_digit_sets() {
        assert_eq!(
            Scan::numbered(" a٤۲ ").ok().map(|s| s.code),
            Some("A42".into())
        );
        for raw in ["", "ABC", "1234567890123", "A-1", "α1"] {
            assert!(Scan::numbered(raw).is_err())
        }
    }
    use super::*;
    use voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest;

    #[test]
    fn patch_distinguishes_omitted_fields_from_explicit_disables() {
        let now = chrono::DateTime::UNIX_EPOCH.naive_utc();
        let mut settings = Settings::default();
        assert!(settings
            .apply(
                UpdateSettingsRequest {
                    menu_orders: Some(false),
                    menu_order_types: Some("pickup, pickup,dine_in".into()),
                    busy_extra_minutes: Some(10),
                    busy_for_minutes: Some(15),
                    ..Default::default()
                },
                now
            )
            .is_ok());
        assert!(!settings.menu_orders && settings.counter_orders);
        assert_eq!(settings.menu_order_types, ["pickup", "dine_in"]);
        settings.clear_inactive_busy_mode(now + chrono::Duration::minutes(14));
        assert_eq!(settings.busy_extra_minutes, 10);
        settings.clear_inactive_busy_mode(now + chrono::Duration::minutes(15));
        assert_eq!(
            (settings.busy_extra_minutes, settings.busy_until),
            (0, None)
        );
    }

    #[test]
    fn busy_duration_required_only_when_enabling() {
        let now = chrono::DateTime::UNIX_EPOCH.naive_utc();
        let mut settings = Settings::default();
        assert!(settings.set_busy(20, None, now).is_err());
        assert!(settings.set_busy(20, Some(60), now).is_ok());
        assert!(settings.set_busy(0, None, now).is_ok());
        assert!(settings.busy_until.is_none());
    }
}

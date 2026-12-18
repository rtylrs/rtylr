pub struct Venue {
    pub name: String,
    pub logo_url: String,
    pub enabled: bool,
    pub customer_numbers: bool,
}

pub enum PagerError {
    VenueNotFound,
    Forbidden,
    Internal,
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
pub mod stats;

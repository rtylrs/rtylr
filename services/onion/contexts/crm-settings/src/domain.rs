use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub default_consent: bool,
    pub from_email: String,
    pub from_name: String,
    pub sms_sender_id: String,
    pub timezone: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub default_consent: bool,
    pub from_email: String,
    pub from_name: String,
    pub sms_sender_id: String,
    pub timezone: String,
}

/// The zone CRM times are shown in: the CRM's own choice, else the business
/// zone, else empty so the client uses the reader's browser zone. Plain `UTC`
/// is the column default in both tables and the CRM picker never offered it,
/// so it counts as no choice.
pub fn effective_timezone(crm: &str, business: &str) -> String {
    [crm, business]
        .into_iter()
        .map(str::trim)
        .find(|zone| is_chosen(zone))
        .unwrap_or_default()
        .to_string()
}

pub fn is_chosen(zone: &str) -> bool {
    let zone = zone.trim();
    !zone.is_empty() && zone != "UTC"
}

#[cfg(test)]
mod tests {
    use super::effective_timezone;

    #[test]
    fn crm_choice_wins_then_business_then_none() {
        assert_eq!(
            effective_timezone("Europe/Paris", "Asia/Beirut"),
            "Europe/Paris"
        );
        assert_eq!(effective_timezone("", "Asia/Beirut"), "Asia/Beirut");
        assert_eq!(effective_timezone("UTC", " Asia/Beirut "), "Asia/Beirut");
        assert_eq!(effective_timezone("UTC", "UTC"), "");
        assert_eq!(effective_timezone("", ""), "");
        assert_eq!(effective_timezone("Etc/UTC", "Asia/Beirut"), "Etc/UTC");
    }
}

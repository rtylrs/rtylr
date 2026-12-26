use voxie_contracts::contracts::hub::notification::v1::types::{
    DeliverySettings, EffectivePreference, PreferenceChoice,
};
pub const CHANNELS: [&str; 3] = ["in_app", "email", "push"];
pub const EVENTS: &[(&str, [bool; 3])] = &[
    ("flow.task.assigned", [true, true, true]),
    ("flow.task.mentioned", [true, true, true]),
    ("flow.task.due_soon", [true, true, true]),
    ("flow.task.keyword", [true, false, true]),
    ("flow.task.commented", [true, false, false]),
    ("flow.task.unblocked", [true, false, false]),
    ("flow.task.status_changed", [true, false, false]),
    ("flow.task.reassigned", [true, false, false]),
    ("flow.task.due_changed", [true, false, false]),
    ("hr.leave.requested", [true, true, true]),
    ("hr.leave.approved", [true, true, true]),
    ("hr.leave.rejected", [true, true, true]),
    ("finance.invoice.overdue", [true, true, false]),
    ("finance.invoice.payment_received", [true, false, false]),
    ("crm.lead.team_assigned", [false, false, false]),
    ("crm.deal.team_assigned", [false, false, false]),
    ("crm.deal.team_stage_changed", [false, false, false]),
    ("crm.lead.assigned", [true, true, true]),
    ("crm.lead.imported", [true, true, false]),
    ("crm.lead.captured", [true, true, false]),
    ("crm.deal.assigned", [true, true, true]),
    ("crm.deal.stage_changed", [true, false, false]),
    ("recruit.application.received", [true, true, false]),
    ("pos.history.voids_flagged", [true, true, false]),
    ("pos.history.short_close_flagged", [true, true, false]),
    ("pos.history.edit_flagged", [true, true, false]),
];
pub fn defaults() -> DeliverySettings {
    DeliverySettings {
        email_mode: "instant".into(),
        digest_time: "08:00".into(),
        timezone: "UTC".into(),
        quiet_enabled: false,
        quiet_start: "20:00".into(),
        quiet_end: "08:00".into(),
        quiet_days: 127,
        paused_until: None,
    }
}
// Queued email and push do not recheck CRM permissions at send time.
fn inbox_only(event: &str) -> bool {
    matches!(
        event,
        "crm.lead.team_assigned" | "crm.deal.team_assigned" | "crm.deal.team_stage_changed"
    )
}
pub fn validate(
    choices: &[PreferenceChoice],
    delivery: Option<&DeliverySettings>,
) -> Result<(), String> {
    if delivery.is_some_and(|d| !(0..=127).contains(&d.quiet_days)) {
        return Err(String::new());
    }
    if choices.len() > 200 {
        return Err("too many choices".into());
    }
    for c in choices {
        if !EVENTS.iter().any(|(name, _)| *name == c.event_type) {
            return Err(format!("unknown event {:?}", c.event_type));
        }
        if inbox_only(&c.event_type) && c.channel != "in_app" && c.enabled {
            return Err("CRM team alerts are available in-app only".into());
        }
        if !CHANNELS.contains(&c.channel.as_str()) {
            return Err(format!("unknown channel {:?}", c.channel));
        }
    }
    let Some(d) = delivery else { return Ok(()) };
    if !matches!(d.email_mode.as_str(), "instant" | "digest") {
        return Err("email mode".into());
    }
    for time in [&d.digest_time, &d.quiet_start, &d.quiet_end] {
        if time.len() != 5
            || !time
                .bytes()
                .enumerate()
                .all(|(i, b)| i == 2 || b.is_ascii_digit())
            || time.as_bytes()[2] != b':'
            || chrono::NaiveTime::parse_from_str(time, "%H:%M").is_err()
        {
            return Err(format!("time {time:?}"));
        }
    }
    if d.timezone.is_empty() || d.timezone.len() > 64 {
        return Err("time zone".into());
    }
    if d.timezone != "Local" && d.timezone.parse::<chrono_tz::Tz>().is_err() {
        return Err(format!("time zone {:?}", d.timezone));
    }
    Ok(())
}
pub type Choices = Vec<(String, String, bool)>;
pub fn resolve(
    own: Choices,
    workspace: Choices,
) -> (Vec<EffectivePreference>, Vec<EffectivePreference>) {
    let mut mine = Vec::new();
    let mut base = Vec::new();
    for &(event, defaults) in EVENTS {
        for (channel, default) in CHANNELS.into_iter().zip(defaults) {
            if inbox_only(event) && channel != "in_app" {
                continue;
            }
            let lookup = |rows: &Choices| {
                rows.iter()
                    .find(|(e, c, _)| e == event && c == channel)
                    .map(|v| v.2)
            };
            let team = lookup(&workspace);
            let enabled = team.unwrap_or(default);
            let mut value = EffectivePreference {
                event_type: event.into(),
                channel: channel.into(),
                enabled,
                workspace_enabled: enabled,
                source: if team.is_some() {
                    "workspace"
                } else {
                    "default"
                }
                .into(),
            };
            base.push(value.clone());
            if let Some(personal) = lookup(&own) {
                value.enabled = personal;
                value.source = "user".into()
            }
            mine.push(value);
        }
    }
    (mine, base)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn team_alerts_never_queue_external_delivery() {
        let choice = ("crm.deal.team_assigned".into(), "email".into(), true);
        let (mine, base) = resolve(vec![choice.clone()], vec![choice]);
        for prefs in [mine, base] {
            let rows: Vec<_> = prefs.iter().filter(|p| inbox_only(&p.event_type)).collect();
            assert_eq!(rows.len(), 3);
            assert!(rows.iter().all(|p| p.channel == "in_app" && !p.enabled));
        }
    }
    #[test]
    fn personal_override_does_not_change_workspace_value() {
        let choice = |v| ("flow.task.assigned".into(), "email".into(), v);
        let (mine, team) = resolve(vec![choice(true)], vec![choice(false)]);
        let email = mine
            .iter()
            .find(|c| c.event_type == "flow.task.assigned" && c.channel == "email")
            .unwrap();
        assert!(email.enabled && !email.workspace_enabled);
        assert!(team.iter().any(|c| c.event_type == email.event_type
            && c.channel == "email"
            && !c.enabled
            && c.source == "workspace"));
    }
    #[test]
    fn delivery_rejects_invalid_clocks_and_zones() {
        let mut d = defaults();
        d.timezone = "Asia/Beirut".into();
        assert!(validate(&[], Some(&d)).is_ok());
        d.quiet_end = "24:00".into();
        assert!(validate(&[], Some(&d)).is_err());
        d.quiet_end = "00:00".into();
        d.timezone = "unknown".into();
        assert!(validate(&[], Some(&d)).is_err());
    }
}

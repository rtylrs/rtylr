//! Widgets shared by the sales screens (port of `sales/components/common.tsx`).

use super::api::{Rep, Sales};
use super::{due_state, today_iso, DueState};
use crate::kit::{self, Choice};
use rtylr_ui::prelude::*;

struct Reps {
    list: Option<Vec<Rep>>,
    requested: bool,
}

impl Global for Reps {}

/// The business's reps, fetched once per session and shared by every screen.
/// Empty until loaded; screens redraw when it arrives.
pub fn reps(cx: &mut App) -> Vec<Rep> {
    if !cx.has_global::<Reps>() {
        cx.set_global(Reps {
            list: None,
            requested: false,
        });
    }
    if let Some(list) = cx.global::<Reps>().list.clone() {
        return list;
    }
    if !cx.global::<Reps>().requested {
        cx.global_mut::<Reps>().requested = true;
        let client = client(cx);
        let task = cx.background_spawn(async move { Sales(&client).list_reps() });
        cx.spawn(async move |cx| {
            let result = task.await;
            let _ = cx.update(|cx| {
                match result {
                    Ok(list) => {
                        let list = list
                            .into_iter()
                            .map(|r| {
                                let name = if r.name.trim().is_empty() {
                                    t_args("crmSales.team.unnamed", &[("id", &r.id)])
                                } else {
                                    r.name.trim().to_string()
                                };
                                Rep { id: r.id, name }
                            })
                            .collect();
                        cx.global_mut::<Reps>().list = Some(list);
                    }
                    Err(e) => {
                        // Allow a later screen to retry.
                        cx.global_mut::<Reps>().requested = false;
                        log::warn!("sales reps unavailable: {e}");
                    }
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
    vec![]
}

/// A rep's display name; unassigned and former teammates are labelled.
pub fn rep_name(id: &str, cx: &mut App) -> String {
    if id.is_empty() || id == "0" {
        return t("crmSales.team.unassigned");
    }
    reps(cx)
        .into_iter()
        .find(|r| r.id == id)
        .map(|r| r.name)
        .unwrap_or_else(|| t("crmSales.team.former"))
}

/// Rep filter options: everyone, unassigned, then each teammate.
pub fn rep_filter_choices(cx: &mut App) -> Vec<Choice> {
    let mut out = vec![
        Choice::new("all", t("crmSales.team.everyone")),
        Choice::new("unassigned", t("crmSales.team.unassigned")),
    ];
    out.extend(reps(cx).into_iter().map(|r| Choice::new(r.id, r.name)));
    out
}

/// Rep picker options for forms: unassigned ("") or a teammate.
pub fn rep_picker_choices(cx: &mut App) -> Vec<Choice> {
    let mut out = vec![Choice::new("", t("crmSales.team.unassigned"))];
    out.extend(reps(cx).into_iter().map(|r| Choice::new(r.id, r.name)));
    out
}

pub fn rep_label(id: &str, cx: &mut App) -> AnyElement {
    let name = rep_name(id, cx);
    let unassigned = id.is_empty() || id == "0";
    if unassigned {
        return widgets::muted(name, cx).into_any_element();
    }
    h_flex()
        .gap_1p5()
        .items_center()
        .child(kit::avatar(kit::initials(&name), cx.theme().primary, 20.))
        .child(div().text_sm().truncate().child(name))
        .into_any_element()
}

pub fn lead_status_tone(status: &str) -> Tone {
    match status {
        "attempting" => Tone::Warning,
        "connected" | "nurture" => Tone::Neutral,
        "qualified" => Tone::Success,
        "disqualified" => Tone::Danger,
        _ => Tone::Info,
    }
}

pub fn lead_status_badge(status: &str) -> AnyElement {
    let s = if status.is_empty() { "new" } else { status };
    widgets::status_tag(t(&format!("crmSales.leadStatus.{s}")), lead_status_tone(s))
        .into_any_element()
}

pub fn deal_status_badge(status: &str) -> AnyElement {
    let s = if status.is_empty() { "open" } else { status };
    let tone = match s {
        "won" => Tone::Success,
        "lost" => Tone::Danger,
        _ => Tone::Info,
    };
    widgets::status_tag(t(&format!("crmSales.dealStatus.{s}")), tone).into_any_element()
}

/// A value with its billing period, e.g. "USD 500.00 / mo"; "—" when empty.
pub fn money_text(value: &str, billing: &str, cx: &mut App) -> String {
    let amount = crate::api::amount(value);
    if value.trim().is_empty() || amount == 0.0 {
        return "—".into();
    }
    let money = crate::api::money(amount, cx);
    match billing {
        "monthly" | "yearly" => format!(
            "{money} {}",
            t(&format!("crmSales.billingSuffix.{billing}"))
        ),
        _ => money,
    }
}

/// A follow-up date: "Overdue"/"Today" in colour, otherwise the date.
pub fn due_label(date: &str, empty: Option<&str>, cx: &App) -> AnyElement {
    match due_state(date, &today_iso()) {
        None => widgets::muted(empty.map(str::to_string).unwrap_or_else(|| "—".into()), cx)
            .into_any_element(),
        Some(DueState::Overdue) => div()
            .text_sm()
            .text_color(cx.theme().danger)
            .child(t("crmSales.due.overdue"))
            .into_any_element(),
        Some(DueState::Today) => div()
            .text_sm()
            .text_color(cx.theme().warning)
            .child(t("crmSales.due.today"))
            .into_any_element(),
        Some(DueState::Upcoming) => div().text_sm().child(format::date(date)).into_any_element(),
    }
}

/// The message for a failed sales request: known conflicts in the reader's
/// language, a 400's own reason, else the caller's fallback key.
pub fn sales_error(e: &ApiError, fallback_key: &str) -> String {
    const CONFLICTS: &[(&str, &str)] = &[
        (
            "This lead is converted; its work continues on its deal",
            "crmSales.errors.leadConverted",
        ),
        (
            "This deal has a contract",
            "crmSales.errors.dealHasContract",
        ),
        (
            "This pipeline still has deals",
            "crmSales.errors.pipelineInUse",
        ),
        (
            "A removed stage still has deals",
            "crmSales.errors.stageInUse",
        ),
        (
            "This import is no longer running",
            "crmSales.errors.importClosed",
        ),
        (
            "Assignee is not a member of this business",
            "crmSales.errors.badAssignee",
        ),
    ];
    let message = e.server_message();
    if let Some((_, key)) = message.and_then(|m| CONFLICTS.iter().find(|(text, _)| *text == m)) {
        return t(key);
    }
    match (e.status(), message) {
        (Some(400), Some(m)) => m.to_string(),
        _ if matches!(
            e,
            ApiError::Network(_) | ApiError::SessionEnded | ApiError::Forbidden(_)
        ) =>
        {
            error_message(e)
        }
        _ => t(fallback_key),
    }
}

/// A sales "couldn't load" block with retry.
pub fn load_failed(
    title: impl Into<SharedString>,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    use gpui_kit::component::button::Button;
    v_flex()
        .w_full()
        .py_8()
        .items_center()
        .gap_2()
        .child(
            gpui_kit::component::Icon::new(IconName::CircleAlert)
                .size_6()
                .text_color(cx.theme().danger),
        )
        .child(div().font_semibold().child(title.into()))
        .child(widgets::muted(t("crmSales.common.refreshAndRetry"), cx))
        .child(
            Button::new("sales-retry")
                .outline()
                .small()
                .label(t("crmSales.common.retry"))
                .on_click(on_retry),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::lead_status_tone;
    use rtylr_ui::widgets::Tone;

    #[test]
    fn unknown_statuses_read_as_new() {
        assert_eq!(lead_status_tone("whatever"), Tone::Info);
        assert_eq!(lead_status_tone("disqualified"), Tone::Danger);
    }
}

//! `/erp/expiry`: batches expiring within 30 days, soonest first (web
//! `Expiry.tsx`).

use super::inventory::{col, col_end, grid_table, mono, row, text, two_line};
use crate::common::{self, LIST_LIMIT};
use contracts::erp::product::v1::{ExpiringItem, ListExpiringItemsQuery, ProductServiceClient};
use gpui_kit::component::button::Button;
use rtylr_ui::prelude::*;

const DAYS_AHEAD: i32 = 30;
const DAY_SECONDS: i64 = 86_400;

/// Whole days from `now` until `raw`, rounded up like the web's `daysUntil`;
/// a bare date is midnight UTC, as `new Date("YYYY-MM-DD")` reads it.
pub(crate) fn days_until(raw: &str, now: jiff::Timestamp) -> Option<i64> {
    let raw = raw.trim();
    let ts = raw
        .parse::<jiff::Timestamp>()
        .ok()
        .or_else(|| {
            raw.parse::<jiff::civil::DateTime>()
                .ok()
                .and_then(|d| d.to_zoned(jiff::tz::TimeZone::UTC).ok())
                .map(|z| z.timestamp())
        })
        .or_else(|| {
            raw.parse::<jiff::civil::Date>()
                .ok()
                .and_then(|d| d.to_zoned(jiff::tz::TimeZone::UTC).ok())
                .map(|z| z.timestamp())
        })?;
    let secs = ts.as_second() - now.as_second();
    Some(-(-secs).div_euclid(DAY_SECONDS))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Urgency {
    Expired,
    Urgent,
    Ok,
}

pub(crate) fn urgency(days: i64) -> Urgency {
    if days < 0 {
        Urgency::Expired
    } else if days <= 7 {
        Urgency::Urgent
    } else {
        Urgency::Ok
    }
}

/// Soonest expiry first; unreadable dates go last.
pub(crate) fn sort_by_expiry(items: &mut [(ExpiringItem, Option<i64>)]) {
    items.sort_by_key(|(_, d)| d.unwrap_or(i64::MAX));
}

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    cx.new(ExpiryPage::new).into()
}

pub struct ExpiryPage {
    items: Loadable<Vec<(ExpiringItem, Option<i64>)>>,
    _load: Option<Task<()>>,
}

impl ExpiryPage {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            items: Loadable::Loading,
            _load: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.items = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                ProductServiceClient(c).list_expiring_items(&ListExpiringItemsQuery {
                    days_ahead: Some(DAYS_AHEAD),
                    limit: Some(LIST_LIMIT),
                    offset: Some(0),
                })
            },
            |this, r, _| {
                let now = jiff::Timestamp::now();
                this.items = r
                    .map(|r| {
                        let mut items: Vec<_> = r
                            .items
                            .into_iter()
                            .map(|i| {
                                let d = days_until(&i.expiry_date, now);
                                (i, d)
                            })
                            .collect();
                        sort_by_expiry(&mut items);
                        items
                    })
                    .into();
            },
        ));
    }

    fn render_table(
        &self,
        items: &[(ExpiringItem, Option<i64>)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if items.is_empty() {
            return widgets::card(cx)
                .child(widgets::empty_state(
                    IconName::CalendarX,
                    t("erp.expiry.empty.title"),
                    Some(t("erp.expiry.empty.description").into()),
                    Some(
                        Button::new("expiry-refresh")
                            .outline()
                            .small()
                            .label(t("erp.expiry.refresh"))
                            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
                            .into_any_element(),
                    ),
                    cx,
                ))
                .into_any_element();
        }
        let cols = [
            col(t("erpCommon.product"), 2.0),
            col(t("erpCommon.batch"), 0.8),
            col_end(t("erpCommon.qtyShort"), 0.6),
            col(t("erpCommon.warehouse"), 1.2),
            col(t("erp.expiry.expiryColumn"), 1.0),
            col(t("erp.expiry.daysLeft"), 0.9),
        ];
        let rows = items
            .iter()
            .map(|(i, days)| {
                let badge = match days {
                    Some(d) => {
                        let (label, tone) = match urgency(*d) {
                            Urgency::Expired => (
                                t_args(
                                    "desktopErp.expiry.overdue",
                                    &[("count", &d.abs().to_string())],
                                ),
                                Tone::Danger,
                            ),
                            Urgency::Urgent => (
                                t_args("desktopErp.expiry.days", &[("count", &d.to_string())]),
                                Tone::Warning,
                            ),
                            Urgency::Ok => (
                                t_args("desktopErp.expiry.days", &[("count", &d.to_string())]),
                                Tone::Success,
                            ),
                        };
                        widgets::status_tag(label, tone).into_any_element()
                    }
                    None => text("—"),
                };
                row(vec![
                    two_line(i.name.clone(), Some(i.sku.clone().into()), cx),
                    mono(i.batch_id.clone(), cx),
                    text(common::qty(i.quantity)),
                    text(i.warehouse_name.clone()),
                    text(format::date(&i.expiry_date)),
                    badge,
                ])
                .link(format!("/erp/products/{}", i.product_id))
            })
            .collect();
        grid_table("expiry-row", &cols, rows, cx).into_any_element()
    }
}

impl Render for ExpiryPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.items.ready().map(|i| {
            let n = i.len() as i64;
            SharedString::from(t_count(
                "desktopErp.expiry.subtitle",
                n,
                &[("count", &n.to_string())],
            ))
        });
        let ready = self
            .items
            .ready()
            .cloned()
            .map(|i| self.render_table(&i, cx));
        let body = common::show(
            &self.items,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-expiry",
            widgets::page_header(t("erpNav.titles.expiry"), subtitle, vec![], cx),
            body,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{days_until, sort_by_expiry, urgency, Urgency};
    use rtylr_api::contracts::erp::product::v1::ExpiringItem;

    fn now() -> jiff::Timestamp {
        "2026-03-10T12:00:00Z".parse().unwrap()
    }

    #[test]
    fn days_round_up_like_the_web() {
        assert_eq!(days_until("2026-03-11T12:00:00Z", now()), Some(1));
        assert_eq!(days_until("2026-03-11T13:00:00Z", now()), Some(2));
        assert_eq!(days_until("2026-03-11", now()), Some(1));
        assert_eq!(days_until("2026-03-08", now()), Some(-2));
        assert_eq!(days_until("soon", now()), None);
    }

    #[test]
    fn urgency_buckets() {
        assert_eq!(urgency(-1), Urgency::Expired);
        assert_eq!(urgency(0), Urgency::Urgent);
        assert_eq!(urgency(7), Urgency::Urgent);
        assert_eq!(urgency(8), Urgency::Ok);
    }

    #[test]
    fn soonest_first_and_unknown_last() {
        let item = |n: &str| ExpiringItem {
            name: n.into(),
            ..Default::default()
        };
        let mut items = vec![
            (item("c"), None),
            (item("b"), Some(9)),
            (item("a"), Some(-3)),
        ];
        sort_by_expiry(&mut items);
        let names: Vec<_> = items.iter().map(|(i, _)| i.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }
}

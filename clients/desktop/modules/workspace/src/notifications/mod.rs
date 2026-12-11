//! `/notifications`: the inbox with views, triage actions and pause; the
//! per-person settings live in `settings`.

pub mod settings;

use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    Icon,
};
use rtylr_api::contracts::hub::notification::v1::{
    ListNotificationsQuery, MarkAllReadRequest, Notification, NotificationServiceClient, PauseNotificationsRequest,
};
use rtylr_ui::prelude::*;

const KINDS: &[&str] = &[
    "assigned", "mentioned", "keyword", "commented", "status_changed", "reassigned", "due_changed", "due_soon",
    "stage_changed", "requested", "approved", "rejected", "overdue", "payment_received", "imported", "captured",
];

pub fn kind_of(event_type: &str) -> &'static str {
    let last = event_type.rsplit('.').next().unwrap_or("");
    KINDS.iter().copied().find(|k| *k == last).unwrap_or("other")
}

/// Locale sentences wrap values in `<actor>` style tags for bolding; the
/// desktop row renders them as plain text.
pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The one-line summary, ported from the web's `Sentence`.
pub fn sentence(n: &Notification) -> String {
    let kind = kind_of(&n.event_type);
    if kind == "other" || n.subject_title.is_empty() {
        return n.title.clone();
    }
    let actor = if n.actor_name.is_empty() { t("notifications.someone") } else { n.actor_name.clone() };
    let object = n.event_type.rsplit('.').nth(1).unwrap_or("");
    let first_line = n.body.lines().next().unwrap_or("").trim().to_string();
    let key = match kind {
        "assigned" if object == "lead" || object == "deal" => format!("notifications.sentence.{object}_assigned"),
        "assigned" if n.actor_id.get() == 0 => "notifications.sentence.assignedNoActor".into(),
        "due_changed" if n.body.trim().is_empty() => "notifications.sentence.due_cleared".into(),
        _ => format!("notifications.sentence.{kind}"),
    };
    let status = match kind {
        "status_changed" => {
            let k = format!("notifications.status.{}", n.body);
            if rtylr_core::i18n::has_key(&k) { t(&k) } else { n.body.clone() }
        }
        "keyword" => n.title.clone(),
        "requested" | "approved" | "rejected" => first_line,
        "due_changed" => format::date(n.body.trim()),
        _ => n.body.clone(),
    };
    strip_tags(&t_args(&key, &[("actor", &actor), ("subject", &n.subject_title), ("status", &status)]))
}

/// A quoted excerpt under the sentence, when the web shows one.
pub fn quote_of(n: &Notification) -> String {
    match kind_of(&n.event_type) {
        "keyword" if n.body == n.subject_title => String::new(),
        "rejected" => n.body.lines().skip(1).collect::<Vec<_>>().join("\n").trim().to_string(),
        "mentioned" | "commented" | "keyword" => n.body.clone(),
        "other" if n.body != n.title => n.body.clone(),
        _ => String::new(),
    }
}

/// A Portal path the desktop can open, from a notification link. Links to
/// other origins are not followed, as on the web.
pub fn local_path(link: &str) -> Option<String> {
    let link = link.trim();
    if link.starts_with('/') && !link.starts_with("//") {
        return Some(link.to_string());
    }
    let rest = link.strip_prefix(ui::PORTAL_URL)?;
    if rest.is_empty() {
        Some("/".into())
    } else if rest.starts_with('/') {
        Some(rest.to_string())
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    All,
    Mentioned,
    Assigned,
    Done,
}

pub struct NotificationsPage {
    view: View,
    unread_only: bool,
    app: Option<String>,
    items: Loadable<Vec<Notification>>,
    cursor: String,
    loading_more: bool,
    paused_until: Option<String>,
    busy: bool,
    _tasks: Vec<Task<()>>,
}

impl NotificationsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            view: View::All,
            unread_only: false,
            app: None,
            items: Loadable::Loading,
            cursor: String::new(),
            loading_more: false,
            paused_until: None,
            busy: false,
            _tasks: vec![],
        };
        this._tasks.push(spawn_api(cx, |c| NotificationServiceClient(c).get_preferences(), |this: &mut Self, r, _| {
            this.paused_until = r.ok().and_then(|p| p.delivery.paused_until).filter(|s| !s.is_empty());
        }));
        this.load(false, cx);
        this
    }

    fn query(&self, cursor: Option<String>) -> ListNotificationsQuery {
        let (kind, unread, done) = match self.view {
            View::Done => (None, None, Some(true)),
            View::All => (None, self.unread_only.then_some(true), None),
            View::Mentioned => (Some("mentioned".into()), self.unread_only.then_some(true), None),
            View::Assigned => (Some("assigned".into()), self.unread_only.then_some(true), None),
        };
        ListNotificationsQuery { limit: Some(30), cursor, app: self.app.clone(), kind, unread, done }
    }

    fn load(&mut self, more: bool, cx: &mut Context<Self>) {
        let cursor = more.then(|| self.cursor.clone()).filter(|c| !c.is_empty());
        if more {
            self.loading_more = true;
        } else {
            self.items = Loadable::Loading;
        }
        let q = self.query(cursor);
        self._tasks.push(spawn_api(cx, move |c| NotificationServiceClient(c).list_notifications(&q), move |this: &mut Self, r, _| {
            this.loading_more = false;
            match r {
                Ok(res) => {
                    this.cursor = res.next_cursor;
                    match (more, this.items.ready_mut()) {
                        (true, Some(items)) => items.extend(res.notifications),
                        _ => this.items = Loadable::Ready(res.notifications),
                    }
                }
                Err(e) if !more => this.items = Loadable::Failed(e),
                Err(_) => {}
            }
        }));
    }

    /// Runs one triage call, then refreshes the list.
    fn act(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        call: impl FnOnce(&rtylr_api::Client) -> Result<(), ApiError> + Send + 'static,
        ok: Option<String>,
    ) {
        self.busy = true;
        self._tasks.push(spawn_api_in(window, cx, call, move |this: &mut Self, r, window, cx| {
            this.busy = false;
            match r {
                Ok(()) => {
                    if let Some(msg) = ok {
                        notify::success(window, msg, cx);
                    }
                    this.load(false, cx);
                }
                Err(_) => notify::error(window, t("notifications.actionFailed"), cx),
            }
        }));
    }

    fn open(&mut self, n: &Notification, window: &mut Window, cx: &mut Context<Self>) {
        let id = n.id;
        if !n.read {
            self.act(window, cx, move |c| NotificationServiceClient(c).mark_notification_read(id, &serde_json::json!({})).map(|_| ()), None);
        }
        if let Some(path) = local_path(&n.link) {
            navigate(path, cx);
        }
    }

    fn pause(&mut self, until: jiff::Timestamp, window: &mut Window, cx: &mut Context<Self>) {
        let body = PauseNotificationsRequest { until: until.to_string() };
        self._tasks.push(spawn_api_in(window, cx, move |c| NotificationServiceClient(c).pause_notifications(&body), |this: &mut Self, r, window, cx| {
            match r {
                Ok(res) => {
                    let until = (!res.paused_until.is_empty()).then_some(res.paused_until);
                    match &until {
                        Some(u) => notify::success(window, t_args("notifications.pause.pausedToast", &[("time", &format::date_time(u))]), cx),
                        None => notify::success(window, t("notifications.pause.resumedToast"), cx),
                    }
                    this.paused_until = until;
                }
                Err(e) => notify::api_error(window, &e, cx),
            }
        }));
    }

    fn render_pause(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(until) = &self.paused_until {
            return h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(widgets::muted(t_args("notifications.pause.pausedUntil", &[("time", &format::date_time(until))]), cx))
                .child(
                    Button::new("resume")
                        .outline()
                        .small()
                        .label(t("notifications.pause.resume"))
                        .on_click(cx.listener(|this, _, window, cx| this.pause(jiff::Timestamp::now(), window, cx))),
                )
                .into_any_element();
        }
        let now = jiff::Timestamp::now();
        let tomorrow = jiff::Zoned::now()
            .date()
            .tomorrow()
            .ok()
            .and_then(|d| d.at(8, 0, 0, 0).to_zoned(jiff::tz::TimeZone::system()).ok())
            .map(|z| z.timestamp())
            .unwrap_or(now);
        let options = [
            ("30m", now + jiff::SignedDuration::from_mins(30)),
            ("1h", now + jiff::SignedDuration::from_hours(1)),
            ("tomorrow", tomorrow),
        ];
        h_flex()
            .flex_row_dir(cx)
            .gap_1()
            .items_center()
            .child(widgets::muted(t("notifications.pause.button"), cx))
            .children(options.into_iter().map(|(key, until)| {
                Button::new(SharedString::from(format!("pause-{key}")))
                    .ghost()
                    .small()
                    .label(t(&format!("notifications.time.pause.{key}")))
                    .tooltip(t("notifications.pause.hint"))
                    .on_click(cx.listener(move |this, _, window, cx| this.pause(until, window, cx)))
            }))
            .into_any_element()
    }

    fn render_row(&self, n: &Notification, cx: &mut Context<Self>) -> AnyElement {
        let id = n.id;
        let key = id.get();
        let quote = quote_of(n);
        let open_n = n.clone();
        let needs_you = n.needs_action && !n.done;
        let snooze_until = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1);
        let snooze_label = t("notifications.time.snooze.hour");
        h_flex()
            .id(SharedString::from(format!("notif-{key}")))
            .flex_row_dir(cx)
            .w_full()
            .gap_3()
            .px_4()
            .py_3()
            .items_start()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(!n.read, |d| d.bg(cx.theme().secondary))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.open(&open_n, window, cx)))
            .child(ui::avatar(if n.actor_name.is_empty() { &n.app } else { &n.actor_name }, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_sm().when(!n.read, |d| d.font_semibold()).text_start(cx).child(sentence(n)))
                    .when(!quote.is_empty(), |d| d.child(widgets::muted(quote.clone(), cx).text_xs().line_clamp(2)))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_2()
                            .items_center()
                            .when(needs_you, |d| d.child(widgets::status_tag(t("notifications.needsYou"), Tone::Warning)))
                            .when(!n.context_label.is_empty(), |d| d.child(widgets::status_tag(n.context_label.clone(), Tone::Neutral)))
                            .child(widgets::muted(format::date_time(&n.created_at), cx).text_xs()),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .when(!n.read, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("read-{key}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::Check))
                                .tooltip(t("notifications.markRead"))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.act(window, cx, move |c| NotificationServiceClient(c).mark_notification_read(id, &serde_json::json!({})).map(|_| ()), None)
                                })),
                        )
                    })
                    .when(!n.done, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("done-{key}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::CheckCheck))
                                .tooltip(t("notifications.done"))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.act(window, cx, move |c| NotificationServiceClient(c).mark_notification_done(id, &serde_json::json!({})).map(|_| ()), None)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("snooze-{key}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::AlarmClock))
                                .tooltip(format!("{} · {}", t("notifications.snooze"), snooze_label))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    let body = serde_json::json!({ "until": snooze_until.to_string() });
                                    this.act(
                                        window,
                                        cx,
                                        move |c| NotificationServiceClient(c).snooze_notification(id, &body).map(|_| ()),
                                        Some(t_args("notifications.snoozedUntil", &[("time", &format::date_time(&snooze_until.to_string()))])),
                                    )
                                })),
                        )
                    })
                    .when(n.subject_id.get() != 0, |d| {
                        let subject = n.subject_title.clone();
                        d.child(
                            Button::new(SharedString::from(format!("mute-{key}")))
                                .ghost()
                                .small()
                                .icon(Icon::new(IconName::BellOff))
                                .tooltip(t(if n.subject_type == "task" { "notifications.mute.task" } else { "notifications.mute.other" }))
                                .disabled(self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.act(
                                        window,
                                        cx,
                                        move |c| NotificationServiceClient(c).mute_notification(id, &serde_json::json!({})).map(|_| ()),
                                        Some(t_args("notifications.muted", &[("subject", &subject)])),
                                    )
                                })),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for NotificationsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items.ready().cloned().unwrap_or_default();
        let unread = items.iter().filter(|n| !n.read).count();
        let waiting = items.iter().filter(|n| n.needs_action && !n.done).count();
        let subtitle = self.items.ready().map(|_| {
            SharedString::from(t_args("notifications.summary", &[("unread", &unread.to_string()), ("waiting", &waiting.to_string())]))
        });
        let mut actions = vec![self.render_pause(cx)];
        if unread > 0 {
            actions.push(
                Button::new("mark-all")
                    .outline()
                    .icon(Icon::new(IconName::CheckCheck))
                    .label(t("notifications.markAllRead"))
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.act(window, cx, |c| NotificationServiceClient(c).mark_all_read(&MarkAllReadRequest {}).map(|_| ()), None)
                    }))
                    .into_any_element(),
            );
        }
        let view = cx.entity().downgrade();
        let mut apps: Vec<String> = items.iter().map(|n| n.app.clone()).collect();
        apps.sort();
        apps.dedup();
        let mut filters = vec![ui::choices(
            "notif-view",
            [View::All, View::Mentioned, View::Assigned, View::Done]
                .into_iter()
                .map(|v| {
                    let key = match v {
                        View::All => "all",
                        View::Mentioned => "mentioned",
                        View::Assigned => "assigned",
                        View::Done => "done",
                    };
                    (v, t(&format!("notifications.filters.{key}")))
                })
                .collect(),
            &self.view,
            move |v, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.view = v;
                    this.load(false, cx);
                });
            },
            cx,
        )
        .into_any_element()];
        if self.view != View::Done {
            filters.push(
                Checkbox::new("unread-only")
                    .label(t("notifications.filters.unreadOnly"))
                    .checked(self.unread_only)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.unread_only = *on;
                        this.load(false, cx);
                    }))
                    .into_any_element(),
            );
        }
        if apps.len() > 1 || self.app.is_some() {
            let view = cx.entity().downgrade();
            let mut options = vec![(None, t("notifications.filters.allApps"))];
            options.extend(apps.iter().map(|a| (Some(a.clone()), crate::team::app_label(a))));
            filters.push(
                ui::choices(
                    "notif-app",
                    options,
                    &self.app,
                    move |a, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.app = a;
                            this.load(false, cx);
                        });
                    },
                    cx,
                )
                .into_any_element(),
            );
        }
        let body = match &self.items {
            Loadable::Ready(items) if items.is_empty() => {
                let msg = match self.view {
                    View::Done => t("notifications.empty.done"),
                    View::Mentioned => t("notifications.empty.kind.mentioned"),
                    View::Assigned => t("notifications.empty.kind.assigned"),
                    View::All if self.unread_only || self.app.is_some() => t("notifications.empty.filtered"),
                    View::All => t("notifications.emptyNoneDescription"),
                };
                widgets::empty_state(IconName::BellRing, t("notifications.emptyAllCaughtUpTitle"), Some(msg.into()), None, cx).into_any_element()
            }
            Loadable::Ready(items) => {
                let items = items.clone();
                let rows: Vec<AnyElement> = items.iter().map(|n| self.render_row(n, cx)).collect();
                v_flex()
                    .gap_3()
                    .when(self.view == View::Done, |d| d.child(widgets::muted(t("notifications.doneHistory"), cx)))
                    .child(v_flex().rounded_lg().border_1().border_color(cx.theme().border).overflow_hidden().children(rows))
                    .when(!self.cursor.is_empty(), |d| {
                        d.child(
                            h_flex().justify_center().child(
                                Button::new("load-more")
                                    .outline()
                                    .label(t("notifications.loadMore"))
                                    .loading(self.loading_more)
                                    .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                        )
                    })
                    .into_any_element()
            }
            other => widgets::loadable(other, cx.listener(|this, _, _, cx| this.load(false, cx)), |_| div().into_any_element(), cx),
        };
        widgets::page(
            "notifications",
            widgets::page_header(t("common.nav.notifications"), subtitle, actions, cx),
            v_flex()
                .gap_4()
                .child(widgets::toolbar(filters, cx).child(div().flex_1()).child(
                    Button::new("notif-settings")
                        .ghost()
                        .small()
                        .icon(Icon::new(IconName::Settings))
                        .label(t("notifications.settings.pageTitle"))
                        .on_click(|_, _, cx| navigate("/settings/notifications", cx)),
                ))
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{kind_of, local_path, quote_of, strip_tags};
    use rtylr_api::contracts::hub::notification::v1::Notification;

    #[test]
    fn kinds_come_from_the_last_event_segment() {
        assert_eq!(kind_of("flow.task.assigned"), "assigned");
        assert_eq!(kind_of("crm.deal.stage_changed"), "stage_changed");
        assert_eq!(kind_of("system.broadcast"), "other");
    }

    #[test]
    fn strips_sentence_markup() {
        assert_eq!(strip_tags("<actor>Sam</actor> assigned you <subject>Fix</subject>"), "Sam assigned you Fix");
        assert_eq!(strip_tags("a < b"), "a < b");
    }

    #[test]
    fn only_portal_links_are_followed() {
        assert_eq!(local_path("/flow/p/1?task=2").as_deref(), Some("/flow/p/1?task=2"));
        assert_eq!(local_path("https://portal.rtylr.com/hr/leave").as_deref(), Some("/hr/leave"));
        assert_eq!(local_path("https://portal.rtylr.com.evil.io/x"), None);
        assert_eq!(local_path("//evil.io/x"), None);
        assert_eq!(local_path("javascript:alert(1)"), None);
    }

    #[test]
    fn declined_leave_quotes_the_reason_line() {
        let n = Notification { event_type: "hr.leave.rejected".into(), body: "3 days\nToo busy".into(), ..Default::default() };
        assert_eq!(quote_of(&n), "Too busy");
    }
}

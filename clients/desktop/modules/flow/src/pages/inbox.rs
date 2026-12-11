//! Flow's inbox: the shared hub notifications narrowed to Flow. The web keeps
//! it fresh over the realtime socket; here it refreshes when the window
//! regains focus and on demand.

use crate::{keys, ui};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    Icon,
};
use rtylr_api::contracts::hub::notification::v1 as hub;
use rtylr_ui::prelude::*;

struct Inbox {
    items: Vec<hub::Notification>,
    next_cursor: String,
}

pub struct InboxPage {
    focus: FocusHandle,
    data: Loadable<Inbox>,
    loading_more: bool,
    marking: bool,
    _load: Option<Task<()>>,
    _write: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

fn page(
    c: &rtylr_api::Client,
    cursor: Option<String>,
) -> Result<hub::ListNotificationsResponse, ApiError> {
    let q = hub::ListNotificationsQuery {
        limit: Some(100),
        cursor,
        app: Some("flow".into()),
        ..Default::default()
    };
    hub::NotificationServiceClient(c).list_notifications(&q)
}

impl InboxPage {
    pub fn new(_: &RouteMatch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        keys::ensure(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let subs = vec![cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.load(cx);
            }
        })];
        let mut this = Self {
            focus,
            data: Loadable::Loading,
            loading_more: false,
            marking: false,
            _load: None,
            _write: None,
            _subs: subs,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.data.ready().is_none() {
            self.data = Loadable::Loading;
        }
        self._load = Some(spawn_api(
            cx,
            |c| page(c, None),
            |this, r, _| {
                this.data = r
                    .map(|r| Inbox {
                        items: r.notifications,
                        next_cursor: r.next_cursor,
                    })
                    .into();
            },
        ));
    }

    fn more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cursor) = self
            .data
            .ready()
            .map(|d| d.next_cursor.clone())
            .filter(|c| !c.is_empty())
        else {
            return;
        };
        self.loading_more = true;
        self._load = Some(spawn_api_in(
            window,
            cx,
            move |c| page(c, Some(cursor)),
            |this, r, window, cx| {
                this.loading_more = false;
                match r {
                    Ok(r) => {
                        if let Some(d) = this.data.ready_mut() {
                            d.items.extend(r.notifications);
                            d.next_cursor = r.next_cursor;
                        }
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn mark_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use rtylr_api::contracts::flow::notification::v1 as flow_n;
        self.marking = true;
        self._write = Some(spawn_api_in(
            window,
            cx,
            |c| {
                flow_n::NotificationServiceClient(c)
                    .mark_all_notifications_read(&flow_n::MarkAllNotificationsReadRequest {})
            },
            |this, r, window, cx| {
                this.marking = false;
                match r {
                    Ok(_) => this.load(cx),
                    Err(_) => {
                        notify::error(window, t("flowToasts.notification.markAllReadFailed"), cx)
                    }
                }
            },
        ));
        cx.notify();
    }

    fn open(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = self.data.ready_mut().and_then(|d| d.items.get_mut(ix)) else {
            return;
        };
        let id = n.id.0;
        let was_unread = !n.read;
        n.read = true;
        if n.subject_type == "task" && n.subject_id.0 != 0 {
            ui::open_task(n.subject_id.0, cx);
        }
        if was_unread {
            self._write = Some(spawn_api_in(
                window,
                cx,
                move |c| {
                    hub::NotificationServiceClient(c)
                        .mark_notification_read(id, &serde_json::json!({}))
                },
                |_, r, window, cx| {
                    if r.is_err() {
                        notify::error(window, t("flowToasts.notification.markReadFailed"), cx);
                    }
                },
            ));
        }
        cx.notify();
    }

    fn row(&self, ix: usize, n: &hub::Notification, cx: &mut Context<Self>) -> AnyElement {
        let title = if n.title.is_empty() {
            n.subject_title.clone()
        } else {
            n.title.clone()
        };
        h_flex()
            .id(SharedString::from(format!("n-{}", n.id.0)))
            .flex_row_dir(cx)
            .w_full()
            .px_4()
            .py_3()
            .gap_3()
            .items_start()
            .border_b_1()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().accent))
            .on_click(cx.listener(move |this, _, window, cx| this.open(ix, window, cx)))
            .child(
                div()
                    .mt_1p5()
                    .size_2()
                    .flex_none()
                    .rounded_full()
                    .when(!n.read, |d| d.bg(cx.theme().primary)),
            )
            .child(ui::avatar(
                if n.actor_name.is_empty() {
                    "?"
                } else {
                    &n.actor_name
                },
                cx,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .text_start(cx)
                            .when(!n.read, |d| d.font_semibold())
                            .child(title),
                    )
                    .when(!n.body.is_empty(), |d| {
                        d.child(widgets::muted(n.body.clone(), cx).line_clamp(2))
                    })
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_2()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .when(!n.context_label.is_empty(), |d| {
                                d.child(ui::dot(ui::hex_color(&n.context_color), cx))
                                    .child(n.context_label.clone())
                            })
                            .when(
                                !n.subject_title.is_empty() && n.subject_title != n.title,
                                |d| d.child(n.subject_title.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format::date_time(&n.created_at)),
            )
            .into_any_element()
    }
}

impl Render for InboxPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unread = self
            .data
            .ready()
            .map(|d| d.items.iter().filter(|n| !n.read).count())
            .unwrap_or(0);
        let mark_all = Button::new("mark-all")
            .ghost()
            .small()
            .icon(Icon::new(IconName::CheckCheck))
            .label(t("flowInbox.markAllRead"))
            .loading(self.marking)
            .disabled(self.marking || unread == 0)
            .on_click(cx.listener(|this, _, window, cx| this.mark_all(window, cx)))
            .into_any_element();
        let refresh = Button::new("refresh")
            .ghost()
            .small()
            .icon(Icon::new(IconName::RefreshCw))
            .tooltip(t("flowInbox.refreshCta"))
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            .into_any_element();
        let body = match &self.data {
            Loadable::Ready(d) if d.items.is_empty() => widgets::empty_state(
                IconName::Inbox,
                t("flowInbox.emptyTitle"),
                Some(t("flowInbox.emptyDescription").into()),
                None,
                cx,
            )
            .into_any_element(),
            Loadable::Ready(d) => {
                let rows: Vec<AnyElement> = d
                    .items
                    .iter()
                    .enumerate()
                    .map(|(ix, n)| self.row(ix, n, cx))
                    .collect();
                let more = !d.next_cursor.is_empty();
                ui::list_card(cx)
                    .children(rows)
                    .when(more, |c| {
                        c.child(
                            div().p_2().flex().justify_center().child(
                                Button::new("more")
                                    .ghost()
                                    .small()
                                    .label(t("desktopFlow.loadMore"))
                                    .loading(self.loading_more)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.more(window, cx)),
                                    ),
                            ),
                        )
                    })
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        let subtitle = (unread > 0).then(|| t_count("flowInbox.unreadCount", unread as i64, &[]));
        ui::page_root(&self.focus, None)
            .child(ui::header(
                t("flowInbox.title"),
                subtitle,
                vec![mark_all, refresh],
                cx,
            ))
            .child(
                div()
                    .id("inbox")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(widgets::readable(880., cx).child(body)),
            )
    }
}

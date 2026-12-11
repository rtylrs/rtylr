//! `/audit`: the workspace audit log, paged server-side, with search and
//! severity refining the current page and a CSV export of that page.

use crate::ui;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    Icon,
};
use rtylr_api::contracts::hub::activity::v1::{
    ActivityEntry, ActivityServiceClient, ListActivityQuery,
};
use rtylr_ui::prelude::*;

const PAGE_SIZE: i32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    All,
    Info,
    Warning,
    Critical,
}

/// Port of the web's `deriveSeverity`: the backend stores none.
pub fn severity(action: &str) -> Severity {
    let a = action.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| a.contains(w));
    if any(&[
        "delete", "remove", "revoke", "disable", "destroy", "fail", "denied", "breach", "block",
    ]) {
        Severity::Critical
    } else if any(&[
        "login",
        "logout",
        "permission",
        "role",
        "password",
        "invite",
        "access",
        "export",
        "deactivat",
        "update",
    ]) {
        Severity::Warning
    } else {
        Severity::Info
    }
}

/// `product.created` → `created`, `stock_adjusted` → `stock adjusted`.
pub fn humanize(value: &str) -> String {
    let tail = value.rsplit('.').next().unwrap_or(value);
    tail.split(['_', '-', '.'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub app: String,
    pub severity: Severity,
    pub created_at: String,
}

pub fn row(e: &ActivityEntry) -> Row {
    let target = if !e.description.trim().is_empty() {
        e.description.trim().to_string()
    } else {
        let id = if e.entity_id.get() != 0 {
            format!(" #{}", e.entity_id)
        } else {
            String::new()
        };
        let s = format!("{}{}", humanize(&e.entity_type), id)
            .trim()
            .to_string();
        if s.is_empty() {
            "—".into()
        } else {
            s
        }
    };
    let actor = if !e.user_name.trim().is_empty() {
        e.user_name.trim().to_string()
    } else if e.user_id.get() != 0 {
        t_args(
            "desktopWorkspace.audit.user",
            &[("id", &e.user_id.to_string())],
        )
    } else {
        t("desktopWorkspace.audit.system")
    };
    let action = humanize(&e.action);
    Row {
        id: e.id.to_string(),
        actor,
        action: if action.is_empty() {
            e.action.clone()
        } else {
            action
        },
        target,
        app: if e.app.is_empty() {
            "hub".into()
        } else {
            e.app.clone()
        },
        severity: severity(&e.action),
        created_at: e.created_at.clone(),
    }
}

fn severity_name(s: Severity) -> &'static str {
    match s {
        Severity::All => "all",
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
}

pub fn to_csv(rows: &[Row]) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = String::from(
        "\"id\",\"actor\",\"action\",\"target\",\"app\",\"severity\",\"created_at\"\n",
    );
    for r in rows {
        let cells = [
            &r.id,
            &r.actor,
            &r.action,
            &r.target,
            &r.app,
            severity_name(r.severity),
            &r.created_at,
        ];
        out.push_str(&cells.iter().map(|c| q(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

pub struct AuditPage {
    page: usize,
    data: Loadable<(Vec<Row>, usize)>,
    search: Entity<InputState>,
    severity: Severity,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

impl AuditPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = ui::input(window, cx, t("desktopWorkspace.audit.search"), "");
        let subs = vec![
            cx.subscribe(&search, |_: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            page: 0,
            data: Loadable::Loading,
            search,
            severity: Severity::All,
            _tasks: vec![],
            _subs: subs,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let offset = self.page as i32 * PAGE_SIZE;
        self._tasks = vec![spawn_api(
            cx,
            move |c| {
                ActivityServiceClient(c).list_activity(&ListActivityQuery {
                    limit: Some(PAGE_SIZE),
                    offset: Some(offset),
                })
            },
            |this: &mut Self, r, _| {
                this.data = r
                    .map(|r| {
                        let rows: Vec<Row> = r.activities.iter().map(row).collect();
                        let total = if r.total > 0 {
                            r.total as usize
                        } else {
                            rows.len()
                        };
                        (rows, total)
                    })
                    .into();
            },
        )];
    }

    fn filtered(&self, cx: &App) -> Vec<Row> {
        let q = ui::value(&self.search, cx).to_lowercase();
        self.data
            .ready()
            .map(|(rows, _)| {
                rows.iter()
                    .filter(|r| {
                        q.is_empty()
                            || [&r.actor, &r.action, &r.target]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&q))
                    })
                    .filter(|r| self.severity == Severity::All || r.severity == self.severity)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.filtered(cx);
        let csv = to_csv(&rows);
        let page = self.page + 1;
        let stamp = jiff::Timestamp::now().as_millisecond();
        let count = rows.len();
        self._tasks.push(spawn_blocking(
            window,
            cx,
            move || {
                let dir = dirs::download_dir()
                    .or_else(dirs::home_dir)
                    .unwrap_or_else(std::env::temp_dir);
                let path = dir.join(format!("rtylr-audit-page-{page}-{stamp}.csv"));
                std::fs::write(&path, csv).map(|_| path)
            },
            move |_, r, window, cx| match r {
                Ok(path) => notify::success(
                    window,
                    t_args(
                        "desktopWorkspace.audit.exported",
                        &[
                            ("count", &count.to_string()),
                            ("path", &path.display().to_string()),
                        ],
                    ),
                    cx,
                ),
                Err(e) => notify::error(window, e.to_string(), cx),
            },
        ));
    }
}

impl Render for AuditPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let export = Button::new("audit-export")
            .outline()
            .icon(Icon::new(IconName::Download))
            .label(t_args(
                "common.management.exportCsvPage",
                &[("page", &(self.page + 1).to_string())],
            ))
            .disabled(self.data.ready().is_none())
            .on_click(cx.listener(|this, _, window, cx| this.export(window, cx)))
            .into_any_element();
        let view = cx.entity().downgrade();
        let filters = widgets::toolbar(
            vec![
                div()
                    .w(px(320.))
                    .child(Input::new(&self.search).cleanable(true))
                    .into_any_element(),
                ui::choices(
                    "severity",
                    [
                        Severity::All,
                        Severity::Info,
                        Severity::Warning,
                        Severity::Critical,
                    ]
                    .into_iter()
                    .map(|s| {
                        (
                            s,
                            t(&format!(
                                "desktopWorkspace.audit.severity.{}",
                                severity_name(s)
                            )),
                        )
                    })
                    .collect(),
                    &self.severity,
                    move |s, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.severity = s;
                            cx.notify();
                        });
                    },
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        );
        let body = match &self.data {
            Loadable::Ready((rows, total)) => {
                let total = *total;
                let filtered = self.filtered(cx);
                let pages = ui::page_count(total, PAGE_SIZE as usize);
                let summary = if total == 0 {
                    t("activity.audit.emptyTitle")
                } else if filtered.len() != rows.len() {
                    t_args(
                        "activity.audit.filteredShowing",
                        &[
                            ("shown", &filtered.len().to_string()),
                            ("total", &total.to_string()),
                        ],
                    )
                } else {
                    let start = self.page * PAGE_SIZE as usize + 1;
                    let end = (start + rows.len()).saturating_sub(1);
                    t_args(
                        "desktopWorkspace.audit.range",
                        &[
                            ("start", &start.to_string()),
                            ("end", &end.to_string()),
                            ("total", &total.to_string()),
                        ],
                    )
                };
                let list = if filtered.is_empty() {
                    widgets::empty_state(
                        IconName::ScrollText,
                        t("activity.audit.emptyTitle"),
                        Some(t("activity.audit.emptyDescription").into()),
                        None,
                        cx,
                    )
                    .into_any_element()
                } else {
                    v_flex()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().border)
                        .children(filtered.iter().map(|r| {
                            let tone = match r.severity {
                                Severity::Critical => Tone::Danger,
                                Severity::Warning => Tone::Warning,
                                _ => Tone::Info,
                            };
                            h_flex()
                                .flex_row_dir(cx)
                                .w_full()
                                .gap_3()
                                .px_4()
                                .py_2()
                                .items_center()
                                .border_b_1()
                                .border_color(cx.theme().border)
                                .child(ui::avatar(&r.actor, cx))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_start(cx)
                                                .child(format!("{} · {}", r.actor, r.action)),
                                        )
                                        .child(
                                            widgets::muted(r.target.clone(), cx)
                                                .text_xs()
                                                .truncate(),
                                        ),
                                )
                                .child(widgets::status_tag(r.app.to_uppercase(), Tone::Neutral))
                                .child(widgets::status_tag(
                                    t(&format!(
                                        "desktopWorkspace.audit.severity.{}",
                                        severity_name(r.severity)
                                    )),
                                    tone,
                                ))
                                .child(
                                    div()
                                        .w(px(160.))
                                        .text_xs()
                                        .text_end(cx)
                                        .child(format::date_time(&r.created_at)),
                                )
                        }))
                        .into_any_element()
                };
                let view = cx.entity().downgrade();
                let page = self.page;
                v_flex()
                    .gap_3()
                    .child(list)
                    .child(ui::pager(
                        "audit-pager",
                        summary,
                        page,
                        pages,
                        move |p, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.page = p;
                                this.load(cx);
                            });
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            other => widgets::loadable(
                other,
                cx.listener(|this, _, _, cx| this.load(cx)),
                |_| div().into_any_element(),
                cx,
            ),
        };
        widgets::page(
            "audit",
            widgets::page_header(
                t("common.nav.auditLog"),
                Some(t("common.management.auditDescription").into()),
                vec![export],
                cx,
            ),
            v_flex().gap_4().child(filters).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{humanize, severity, to_csv, Row, Severity};

    #[test]
    fn severity_follows_the_action_verb() {
        assert_eq!(severity("member.deleted"), Severity::Critical);
        assert_eq!(severity("auth.login_failed"), Severity::Critical);
        assert_eq!(severity("role.updated"), Severity::Warning);
        assert_eq!(severity("product.created"), Severity::Info);
    }

    #[test]
    fn humanize_and_csv_quote_like_the_web() {
        assert_eq!(humanize("product.stock_adjusted"), "stock adjusted");
        let r = Row {
            id: "1".into(),
            actor: "Sam \"S\"".into(),
            action: "created".into(),
            target: "a,b".into(),
            app: "erp".into(),
            severity: Severity::Info,
            created_at: "2026-01-01".into(),
        };
        let csv = to_csv(&[r]);
        assert!(csv.ends_with(
            "\"1\",\"Sam \"\"S\"\"\",\"created\",\"a,b\",\"erp\",\"info\",\"2026-01-01\"\n"
        ));
    }
}

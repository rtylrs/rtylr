//! `/finance/invoices`: status tabs, paging, send / record payment, bulk send,
//! QuickBooks and Xero exports and the unbilled billable-time panel (web
//! `Invoices.tsx`).

use super::payment::{payment_success, PaymentForm};
use super::shared::{invoice_status_label, invoice_status_tag};
use crate::calc::{self, InvoiceStatus};
use crate::common::{self, col, end_col, flex_col};
use contracts::finance::invoices::v1::{
    CreateInvoiceRequest, InvoiceItem, InvoiceSummary, InvoicesServiceClient, ListInvoicesQuery,
    ListInvoicesResponse,
};
use contracts::hr::time_entry::v1::{ListTimeEntriesQuery, TimeEntryServiceClient};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputState},
};
use rtylr_api::{ApiError, Client};
use rtylr_ui::prelude::*;
use std::collections::BTreeSet;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| InvoicesPage::new(window, cx)).into()
}

const PAGE_SIZE: i64 = 50;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    All,
    Status(InvoiceStatus),
}

#[derive(Clone, Debug)]
pub struct Unbilled {
    pub id: i64,
    pub date: String,
    pub description: String,
    pub minutes: i64,
    pub project_id: Option<i64>,
}

pub struct InvoicesPage {
    tab: Tab,
    page: i64,
    data: Loadable<ListInvoicesResponse>,
    selected: BTreeSet<i64>,
    payment: Option<PaymentForm>,
    saving: bool,
    exporting: bool,
    unbilled: Option<Vec<Unbilled>>,
    picked: BTreeSet<i64>,
    bill_to: Entity<InputState>,
    billing: bool,
    _load: Option<Task<()>>,
    _work: Option<Task<()>>,
    _unbilled: Option<Task<()>>,
}

fn hours(minutes: i64) -> f64 {
    (minutes as f64 / 60.0 * 100.0).round() / 100.0
}

fn fetch_unbilled(c: &Client) -> Option<Vec<Unbilled>> {
    let from = format::today()
        .checked_sub(jiff::Span::new().days(90))
        .ok()?
        .to_string();
    let to = common::today();
    let mut out = Vec::new();
    let mut offset = 0;
    for _ in 0..50 {
        let r = TimeEntryServiceClient(c)
            .list_time_entries(&ListTimeEntriesQuery {
                is_billable: Some(true),
                status: Some("approved".into()),
                from_date: Some(from.clone()),
                to_date: Some(to.clone()),
                limit: Some(200),
                offset: Some(offset),
                ..Default::default()
            })
            .ok()?;
        let n = r.entries.len() as i32;
        out.extend(r.entries.into_iter().map(|e| Unbilled {
            id: e.id.get(),
            date: e.date,
            description: e.description,
            minutes: e.duration_minutes as i64,
            project_id: e.project_id.map(|p| p.get()),
        }));
        offset += n;
        if n == 0 || offset as i64 >= r.total {
            break;
        }
    }
    Some(out)
}

fn export_rows(c: &Client, status: Option<String>) -> Result<Vec<InvoiceSummary>, ApiError> {
    let mut all = Vec::new();
    for page in 1..=200 {
        let r = InvoicesServiceClient(c).list_invoices(&ListInvoicesQuery {
            status: status.clone(),
            page: Some(page),
            page_size: Some(500),
            ..Default::default()
        })?;
        let n = r.invoices.len();
        all.extend(r.invoices);
        if n == 0 || !r.has_more {
            break;
        }
    }
    Ok(all)
}

fn number(i: &InvoiceSummary) -> String {
    let n = i.invoice_number.trim();
    if n.is_empty() {
        i.id.to_string()
    } else {
        n.to_string()
    }
}

impl InvoicesPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bill_to = common::input(window, cx, t("finance.unbilled.billToPlaceholder"), "");
        let mut p = Self {
            tab: Tab::All,
            page: 1,
            data: Loadable::Loading,
            selected: BTreeSet::new(),
            payment: None,
            saving: false,
            exporting: false,
            unbilled: None,
            picked: BTreeSet::new(),
            bill_to,
            billing: false,
            _load: None,
            _work: None,
            _unbilled: None,
        };
        p.load(cx);
        p._unbilled = Some(spawn_api(
            cx,
            |c| Ok(fetch_unbilled(c)),
            |this, r: Result<_, ApiError>, _| {
                this.unbilled = r.ok().flatten();
            },
        ));
        p
    }

    fn status_filter(&self) -> Option<String> {
        match self.tab {
            Tab::All => None,
            Tab::Status(s) => Some(s.api().to_string()),
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.data = Loadable::Loading;
        let q = ListInvoicesQuery {
            status: self.status_filter(),
            page: Some(self.page),
            page_size: Some(PAGE_SIZE),
            ..Default::default()
        };
        self._load = Some(spawn_api(
            cx,
            move |c| InvoicesServiceClient(c).list_invoices(&q),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab != self.tab {
            self.tab = tab;
            self.page = 1;
            self.selected.clear();
            self.load(cx);
        }
    }

    fn open_payment(&mut self, inv: &InvoiceSummary, window: &mut Window, cx: &mut Context<Self>) {
        let due = (inv.total - inv.amount_paid).max(0.0);
        self.payment = Some(PaymentForm::new(
            inv.id.get(),
            number(inv),
            due,
            &inv.currency,
            window,
            cx,
        ));
        cx.notify();
    }

    fn submit_payment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.payment.as_mut() else {
            return;
        };
        let Some(input) = form.validate(cx) else {
            cx.notify();
            return;
        };
        let key = form.key.clone();
        self.saving = true;
        self._work = Some(spawn_api_in(
            window,
            cx,
            move |c| crate::api::record_payment(c, &input, &key).map(|_| input),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(p) => {
                        payment_success(window, p.amount, &p.currency, cx);
                        this.payment = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn confirm_send(
        &mut self,
        ids: Vec<(i64, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let title = if ids.len() == 1 {
            t_args("desktopFinance.send.title", &[("id", &ids[0].1)])
        } else {
            t_count("desktopFinance.send.bulkTitle", ids.len() as i64, &[])
        };
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            title,
            t("financeInvoices.send.notice"),
            false,
            move |window, cx| {
                let ids = ids.clone();
                let _ = view.update(cx, |this, cx| this.send(ids, window, cx));
            },
        );
    }

    fn send(&mut self, ids: Vec<(i64, String)>, window: &mut Window, cx: &mut Context<Self>) {
        let keyed: Vec<(i64, String)> = ids
            .iter()
            .map(|(id, _)| (*id, crate::api::idempotency_key()))
            .collect();
        self.saving = true;
        self._work = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                Ok(keyed
                    .iter()
                    .map(|(id, key)| (*id, crate::api::send_invoice(c, *id, key)))
                    .collect::<Vec<_>>())
            },
            |this, r: Result<_, ApiError>, window, cx| {
                this.saving = false;
                let results = r.unwrap_or_default();
                let sent: Vec<i64> = results
                    .iter()
                    .filter(|(_, r)| r.is_ok())
                    .map(|(id, _)| *id)
                    .collect();
                for id in &sent {
                    this.selected.remove(id);
                }
                if let Some((_, Err(e))) = results.iter().find(|(_, r)| r.is_err()) {
                    notify::api_error(window, e, cx);
                }
                if !sent.is_empty() {
                    notify::success(
                        window,
                        t_count("desktopFinance.send.sentCount", sent.len() as i64, &[]),
                        cx,
                    );
                }
                this.load(cx);
            },
        ));
    }

    fn export(&mut self, xero: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        self.exporting = true;
        let status = self.status_filter();
        self._work = Some(spawn_api_in(
            window,
            cx,
            move |c| export_rows(c, status),
            move |this, r, window, cx| {
                this.exporting = false;
                match r {
                    Ok(rows) => {
                        let (name, table) = if xero {
                            ("xero_invoices.csv", xero_csv(&rows))
                        } else {
                            ("quickbooks_invoices.csv", quickbooks_csv(&rows))
                        };
                        common::export_csv(name, &table, window, cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn bill_hours(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = common::value(&self.bill_to, cx);
        let picked: Vec<Unbilled> = self
            .unbilled
            .iter()
            .flatten()
            .filter(|e| self.picked.contains(&e.id))
            .cloned()
            .collect();
        if picked.is_empty() || client.is_empty() || self.billing {
            return;
        }
        let today = common::today();
        let body = CreateInvoiceRequest {
            client_name: client,
            issue_date: today.clone(),
            due_date: today,
            currency: crate::settings::currency(cx),
            discount_type: "fixed".into(),
            items: picked
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let d = format!("{} {}", e.date, e.description).trim().to_string();
                    InvoiceItem {
                        description: if d.is_empty() {
                            format!("Time entry {}", e.id)
                        } else {
                            d
                        },
                        quantity: hours(e.minutes),
                        unit: "hour".into(),
                        sort_order: (i as i64).into(),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        };
        let ids: Vec<i64> = picked.iter().map(|e| e.id).collect();
        self.billing = true;
        self._work = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let inv = InvoicesServiceClient(c).create_invoice(&body)?;
                let marked = contracts::hr::compat::v1::CompatibilityServiceClient(c)
                    .mark_time_entries_invoiced(&serde_json::json!({ "entry_ids": ids, "invoice_id": inv.invoice.id.get() }));
                Ok((ids, marked))
            },
            |this, r, window, cx| {
                this.billing = false;
                match r {
                    Ok((ids, Ok(v))) => {
                        let n = |a: &str, b: &str| {
                            v.get(a)
                                .or_else(|| v.get(b))
                                .and_then(|x| x.as_i64())
                                .unwrap_or(0)
                                .to_string()
                        };
                        notify::success(
                            window,
                            t_args(
                                "finance.unbilled.markedDone",
                                &[
                                    ("marked", &n("marked_count", "markedCount")),
                                    ("skipped", &n("skipped_count", "skippedCount")),
                                ],
                            ),
                            cx,
                        );
                        if let Some(list) = this.unbilled.as_mut() {
                            list.retain(|e| !ids.contains(&e.id));
                        }
                        this.picked.clear();
                        this.load(cx);
                    }
                    Ok((_, Err(e))) => {
                        notify::api_error(window, &e, cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn render_unbilled(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.unbilled.as_ref().filter(|l| !l.is_empty())?;
        let ready = !self.picked.is_empty()
            && !common::value(&self.bill_to, cx).is_empty()
            && !self.billing;
        let label = if self.billing {
            t("finance.unbilled.working")
        } else {
            t_count(
                "finance.unbilled.billSelected",
                self.picked.len() as i64,
                &[],
            )
        };
        Some(
            widgets::card(cx)
                .border_color(cx.theme().info)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .justify_between()
                        .child(widgets::section_title(
                            format!("{} ({})", t("finance.unbilled.title"), list.len()),
                            cx,
                        ))
                        .child(
                            common::outline_button("bill-hours", label)
                                .disabled(!ready)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.bill_hours(window, cx)),
                                ),
                        ),
                )
                .child(widgets::muted(t("finance.unbilled.hint"), cx))
                .child(div().max_w(px(320.)).child(Input::new(&self.bill_to)))
                .children(list.iter().take(8).map(|e| {
                    let id = e.id;
                    let desc = if e.description.is_empty() {
                        e.project_id.map(|p| p.to_string()).unwrap_or_default()
                    } else {
                        e.description.clone()
                    };
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .text_sm()
                        .child(
                            Checkbox::new(SharedString::from(format!("hour-{id}")))
                                .checked(self.picked.contains(&id))
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    if *checked {
                                        this.picked.insert(id)
                                    } else {
                                        this.picked.remove(&id)
                                    };
                                    cx.notify();
                                })),
                        )
                        .child(div().w(px(100.)).child(e.date.clone()))
                        .child(div().flex_1().truncate().text_start(cx).child(desc))
                        .child(format!("{} h", common::num_text(hours(e.minutes))))
                }))
                .when(list.len() > 8, |d| {
                    d.child(widgets::muted(format!("+{}", list.len() - 8), cx))
                })
                .into_any_element(),
        )
    }

    fn render_table(&self, data: &ListInvoicesResponse, cx: &mut Context<Self>) -> AnyElement {
        if data.invoices.is_empty() {
            return widgets::empty_state(
                IconName::FileText,
                t("financeInvoices.emptyTitle"),
                Some(t("financeInvoices.emptyDescription").into()),
                can(cx, "finance:invoices:create").then(|| {
                    Button::new("empty-new")
                        .outline()
                        .small()
                        .label(t("financeInvoices.emptyCta"))
                        .on_click(|_, _, cx| navigate("/finance/invoices/new", cx))
                        .into_any_element()
                }),
                cx,
            )
            .into_any_element();
        }
        let cols = [
            col("", 36.),
            col(t("desktopFinance.invoices.number"), 150.),
            flex_col(t("financeInvoices.detail.client")),
            end_col(t("financeCommon.amount"), 150.),
            col(t("financeCommon.status"), 110.),
            col(t("financeInvoices.new.due"), 120.),
            col(t("financeCommon.actions"), 210.),
        ];
        let can_pay = can(cx, "finance:invoices:create");
        let rows = data
            .invoices
            .iter()
            .map(|inv| {
                let id = inv.id.get();
                let status = InvoiceStatus::from_api(&inv.status);
                let to = format!("/finance/invoices/{id}");
                let to2 = to.clone();
                let label = number(inv);
                let inv2 = inv.clone();
                let mut actions = h_flex().flex_row_dir(cx).gap_1().child(
                    Button::new(SharedString::from(format!("view-{id}")))
                        .ghost()
                        .small()
                        .icon(IconName::Eye)
                        .label(t("desktopFinance.actions.view"))
                        .on_click(move |_, _, cx| navigate(to2.clone(), cx)),
                );
                if status == InvoiceStatus::Draft {
                    let l = label.clone();
                    actions = actions.child(
                        Button::new(SharedString::from(format!("send-{id}")))
                            .ghost()
                            .small()
                            .icon(IconName::Send)
                            .label(t("finance.invoices.send"))
                            .tooltip(t("finance.invoices.sendTooltip"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_send(vec![(id, l.clone())], window, cx)
                            })),
                    );
                }
                if can_pay && matches!(status, InvoiceStatus::Sent | InvoiceStatus::Overdue) {
                    actions = actions.child(
                        Button::new(SharedString::from(format!("pay-{id}")))
                            .ghost()
                            .small()
                            .icon(IconName::CircleCheck)
                            .label(t("finance.invoices.markPaid"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_payment(&inv2, window, cx)
                            })),
                    );
                }
                let due_color = (status == InvoiceStatus::Overdue).then(|| cx.theme().danger);
                common::table_row(
                    &cols,
                    vec![
                        Checkbox::new(SharedString::from(format!("sel-{id}")))
                            .checked(self.selected.contains(&id))
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                if *checked {
                                    this.selected.insert(id)
                                } else {
                                    this.selected.remove(&id)
                                };
                                cx.notify();
                            }))
                            .into_any_element(),
                        div()
                            .id(SharedString::from(format!("num-{id}")))
                            .truncate()
                            .font_semibold()
                            .cursor_pointer()
                            .child(label)
                            .on_click(move |_, _, cx| navigate(to.clone(), cx))
                            .into_any_element(),
                        common::text(inv.client_name.clone()),
                        common::strong(format::money(inv.total, &inv.currency)),
                        invoice_status_tag(status),
                        div()
                            .when_some(due_color, |d, c| d.text_color(c))
                            .child(common::day(&inv.due_date))
                            .into_any_element(),
                        actions.into_any_element(),
                    ],
                    cx,
                )
                .into_any_element()
            })
            .collect();
        let page = self.page as usize;
        v_flex()
            .gap_2()
            .child(common::table("invoice-table", &cols, rows, 900., cx))
            .child(common::pager(
                page,
                data.has_more,
                cx.listener(|this, p: &usize, _, cx| {
                    this.page = *p as i64;
                    this.load(cx);
                }),
                cx,
            ))
            .into_any_element()
    }
}

fn quickbooks_csv(rows: &[InvoiceSummary]) -> Vec<Vec<String>> {
    let mut out = vec![[
        "InvoiceNo",
        "Customer",
        "InvoiceDate",
        "DueDate",
        "Amount",
        "Memo",
        "Class",
    ]
    .map(String::from)
    .to_vec()];
    out.extend(rows.iter().map(|i| {
        vec![
            number(i),
            i.client_name.clone(),
            i.issue_date.clone(),
            i.due_date.clone(),
            common::money_csv(i.total),
            i.status.clone(),
            "Finance".into(),
        ]
    }));
    out
}

fn xero_csv(rows: &[InvoiceSummary]) -> Vec<Vec<String>> {
    let mut out = vec![[
        "*ContactName",
        "*InvoiceNumber",
        "*InvoiceDate",
        "*DueDate",
        "*Description",
        "*Quantity",
        "*UnitAmount",
        "*AccountCode",
        "TaxType",
    ]
    .map(String::from)
    .to_vec()];
    out.extend(rows.iter().map(|i| {
        let n = number(i);
        vec![
            i.client_name.clone(),
            n.clone(),
            i.issue_date.clone(),
            i.due_date.clone(),
            format!("Invoice {n}"),
            "1".into(),
            common::money_csv(i.total),
            "200".into(),
            "Tax on Sales".into(),
        ]
    }));
    out
}

impl Render for InvoicesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.data.ready().map(|d| {
            let totals = calc::totals_by_currency(
                d.invoices.iter().map(|i| (i.currency.as_str(), i.total)),
                &crate::settings::currency(cx),
            );
            let total = totals
                .iter()
                .map(|(c, a)| format::money(*a, c))
                .collect::<Vec<_>>()
                .join(" + ");
            SharedString::from(t_count(
                "desktopFinance.invoices.summary",
                d.invoices.len() as i64,
                &[("total", &total)],
            ))
        });
        let mut actions = vec![];
        if !self.selected.is_empty() {
            let n = self.selected.len() as i64;
            actions.push(
                common::outline_button(
                    "bulk-send",
                    t_count("desktopFinance.send.selected", n, &[]),
                )
                .icon(IconName::Send)
                .disabled(self.saving)
                .on_click(cx.listener(|this, _, window, cx| {
                    let labels: Vec<(i64, String)> = this
                        .selected
                        .iter()
                        .map(|id| {
                            let l = this
                                .data
                                .ready()
                                .and_then(|d| d.invoices.iter().find(|i| i.id.get() == *id))
                                .map(number)
                                .unwrap_or_else(|| id.to_string());
                            (*id, l)
                        })
                        .collect();
                    this.confirm_send(labels, window, cx)
                }))
                .into_any_element(),
            );
        }
        actions.push(
            common::outline_button("export-qb", "QuickBooks")
                .icon(IconName::FileSpreadsheet)
                .disabled(self.exporting)
                .on_click(cx.listener(|this, _, window, cx| this.export(false, window, cx)))
                .into_any_element(),
        );
        actions.push(
            common::outline_button("export-xero", "Xero")
                .icon(IconName::Download)
                .disabled(self.exporting)
                .on_click(cx.listener(|this, _, window, cx| this.export(true, window, cx)))
                .into_any_element(),
        );
        if can(cx, "finance:recurring_invoices:view") {
            actions.push(
                common::outline_button("recurring", t("financeInvoices.list.recurring"))
                    .on_click(|_, _, cx| navigate("/finance/invoices/recurring", cx))
                    .into_any_element(),
            );
        }
        if can(cx, "finance:invoices:create") {
            actions.push(
                common::primary_button(
                    "new-invoice",
                    t("financeInvoices.emptyCta"),
                    IconName::Plus,
                )
                .on_click(|_, _, cx| navigate("/finance/invoices/new", cx))
                .into_any_element(),
            );
        }

        let mut tabs = vec![(
            Tab::All,
            SharedString::from(t("desktopFinance.invoices.all")),
        )];
        for s in [
            InvoiceStatus::Draft,
            InvoiceStatus::Sent,
            InvoiceStatus::Paid,
            InvoiceStatus::Overdue,
        ] {
            let mut label = invoice_status_label(s);
            if self.tab == Tab::All {
                if let Some(d) = self.data.ready() {
                    let n = d
                        .invoices
                        .iter()
                        .filter(|i| InvoiceStatus::from_api(&i.status) == s)
                        .count();
                    label = format!("{label} ({n})");
                }
            }
            tabs.push((Tab::Status(s), label.into()));
        }
        let tabs = common::segmented(
            "inv-tab",
            tabs,
            self.tab,
            {
                let view = cx.entity().downgrade();
                move |tab, _, cx| {
                    let _ = view.update(cx, |this, cx| this.set_tab(tab, cx));
                }
            },
            cx,
        );

        let payment = self.payment.as_ref().map(|f| {
            f.render(
                self.saving,
                cx.listener(|this, _, _, cx| {
                    this.payment = None;
                    cx.notify();
                }),
                cx.listener(|this, _, window, cx| this.submit_payment(window, cx)),
                cx,
            )
        });
        let unbilled = self.render_unbilled(cx);
        let ready = self
            .data
            .ready()
            .cloned()
            .map(|d| self.render_table(&d, cx));
        let body = common::show(
            &self.data,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "finance-invoices",
            widgets::page_header(t("financeInvoices.list.title"), subtitle, actions, cx),
            v_flex()
                .gap_4()
                .children(unbilled)
                .child(tabs)
                .children(payment)
                .child(body),
        )
    }
}

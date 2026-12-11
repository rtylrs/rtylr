//! `/finance/invoices/:id`: the invoice as issued, its balance, payment
//! history, client and Work project, with clone / pay / send / void (web
//! `InvoiceDetail.tsx`).

use super::payment::{payment_success, PaymentForm};
use super::shared::{back_header, invoice_status_tag};
use crate::calc::InvoiceStatus;
use crate::common::{self, col, end_col, flex_col, Choice, ChoiceSelect};
use contracts::finance::invoices::v1::{
    GetInvoiceResponse, InvoiceDetail as Detail, InvoicesServiceClient, SetInvoiceProjectBody,
    UpdateInvoiceStatusBody,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    select::{Select, SelectEvent},
};
use rtylr_ui::prelude::*;

pub fn build(m: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    let id = m.id("id");
    match id {
        Some(id) => cx.new(|cx| InvoiceDetailPage::new(id, cx)).into(),
        None => crate::common::redirect("/finance/invoices".into(), cx),
    }
}

pub type WorkProject = (i64, String);

/// Active shared Work projects for the picker; `None` when Work is absent
/// or unreadable, which never blocks invoicing.
pub fn load_projects(c: &rtylr_api::Client) -> Option<Vec<WorkProject>> {
    let r = contracts::flow::project::v2::ProjectServiceClient(c)
        .list_projects(&contracts::flow::project::v2::ListProjectsQuery {
            status: Some("active".into()),
            page: Some(1),
            limit: Some(100),
            ..Default::default()
        })
        .ok()?;
    let mut v: Vec<WorkProject> = r
        .projects
        .into_iter()
        .filter(|p| !p.is_personal && p.id.get() != 0)
        .map(|p| (p.id.get(), p.name))
        .collect();
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    Some(v)
}

pub fn project_choices(projects: &[WorkProject], current: Option<i64>) -> Vec<Choice> {
    let mut items = vec![Choice::new("0", t("financeInvoices.new.noProject"))];
    items.extend(
        projects
            .iter()
            .map(|(id, n)| Choice::new(id.to_string(), n.clone())),
    );
    if let Some(cur) = current.filter(|c| *c != 0 && !projects.iter().any(|p| p.0 == *c)) {
        items.push(Choice::new(
            cur.to_string(),
            t_args(
                "financeInvoices.new.projectFallback",
                &[("id", &cur.to_string())],
            ),
        ));
    }
    items
}

pub struct InvoiceDetailPage {
    id: i64,
    data: Loadable<GetInvoiceResponse>,
    projects: Option<Vec<WorkProject>>,
    payment: Option<PaymentForm>,
    project_select: Option<ChoiceSelect>,
    saving: bool,
    _load: Option<Task<()>>,
    _projects: Option<Task<()>>,
    _work: Option<Task<()>>,
    _sub: Option<Subscription>,
}

impl InvoiceDetailPage {
    fn new(id: i64, cx: &mut Context<Self>) -> Self {
        let mut p = Self {
            id,
            data: Loadable::Loading,
            projects: None,
            payment: None,
            project_select: None,
            saving: false,
            _load: None,
            _projects: None,
            _work: None,
            _sub: None,
        };
        p.load(cx);
        p._projects = Some(spawn_api(
            cx,
            |c| Ok(load_projects(c)),
            |this, r: Result<_, rtylr_api::ApiError>, _| this.projects = r.ok().flatten(),
        ));
        p
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let id = self.id;
        self.data = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            move |c| InvoicesServiceClient(c).get_invoice(id),
            |this, r, _| this.data = r.into(),
        ));
    }

    fn invoice(&self) -> Option<&Detail> {
        self.data.ready().map(|d| &d.invoice)
    }

    fn number(&self) -> String {
        self.invoice()
            .map(|i| {
                if i.invoice_number.trim().is_empty() {
                    i.id.to_string()
                } else {
                    i.invoice_number.clone()
                }
            })
            .unwrap_or_default()
    }

    fn open_payment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inv) = self.invoice().cloned() else {
            return;
        };
        self.payment = Some(PaymentForm::new(
            inv.id.get(),
            self.number(),
            inv.amount_due.max(0.0),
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

    fn confirm_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let id = self.id;
        notify::confirm(
            window,
            cx,
            t_args("desktopFinance.send.title", &[("id", &self.number())]),
            t("financeInvoices.send.notice"),
            false,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    let key = crate::api::idempotency_key();
                    this.saving = true;
                    this._work = Some(spawn_api_in(
                        window,
                        cx,
                        move |c| crate::api::send_invoice(c, id, &key),
                        |this, r, window, cx| {
                            this.saving = false;
                            match r {
                                Ok(_) => {
                                    notify::success(
                                        window,
                                        t_count("desktopFinance.send.sentCount", 1, &[]),
                                        cx,
                                    );
                                    this.load(cx);
                                }
                                Err(e) => notify::api_error(window, &e, cx),
                            }
                        },
                    ));
                });
            },
        );
    }

    fn confirm_void(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let id = self.id;
        let number = self.number();
        notify::confirm(
            window,
            cx,
            t("financeInvoices.detail.void"),
            t_args("desktopFinance.void.confirm", &[("id", &number)]),
            true,
            move |window, cx| {
                let number = number.clone();
                let _ = view.update(cx, |this, cx| {
                    this.saving = true;
                    this._work = Some(spawn_api_in(
                        window,
                        cx,
                        move |c| {
                            InvoicesServiceClient(c).update_invoice_status(
                                id,
                                &UpdateInvoiceStatusBody {
                                    status: InvoiceStatus::Cancelled.api().into(),
                                },
                            )
                        },
                        move |this, r, window, cx| {
                            this.saving = false;
                            match r {
                                Ok(_) => {
                                    notify::success(
                                        window,
                                        t_args("desktopFinance.void.done", &[("id", &number)]),
                                        cx,
                                    );
                                    navigate("/finance/invoices", cx);
                                }
                                Err(e) => notify::api_error(window, &e, cx),
                            }
                        },
                    ));
                });
            },
        );
    }

    fn edit_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.invoice().and_then(|i| i.project_id).map(|p| p.get());
        let items = project_choices(self.projects.as_deref().unwrap_or_default(), current);
        let sel = common::select(window, cx, items, Some(&current.unwrap_or(0).to_string()));
        self._sub = Some(cx.subscribe_in(
            &sel,
            window,
            |this, _, ev: &SelectEvent<Vec<Choice>>, window, cx| {
                let SelectEvent::Confirm(Some(v)) = ev else {
                    return;
                };
                let next: i64 = v.parse().unwrap_or(0);
                let current = this
                    .invoice()
                    .and_then(|i| i.project_id)
                    .map(|p| p.get())
                    .unwrap_or(0);
                if next == current {
                    this.project_select = None;
                    cx.notify();
                    return;
                }
                let id = this.id;
                this.saving = true;
                this._work = Some(spawn_api_in(
                    window,
                    cx,
                    move |c| {
                        InvoicesServiceClient(c).set_invoice_project(
                            id,
                            &SetInvoiceProjectBody {
                                project_id: Some(next.into()),
                            },
                        )
                    },
                    |this, r, window, cx| {
                        this.saving = false;
                        match r {
                            Ok(res) => {
                                if let Some(d) = this.data.ready_mut() {
                                    d.invoice.project_id = res.invoice.project_id;
                                }
                                this.project_select = None;
                                notify::success(
                                    window,
                                    t("financeInvoices.detail.projectChanged"),
                                    cx,
                                );
                            }
                            Err(e) => notify::error(
                                window,
                                e.server_message().map(str::to_string).unwrap_or_else(|| {
                                    t("financeInvoices.detail.projectChangeFailed")
                                }),
                                cx,
                            ),
                        }
                    },
                ));
            },
        ));
        self.project_select = Some(sel);
        cx.notify();
    }

    fn preview(&self, inv: &Detail, cx: &App) -> AnyElement {
        let s = crate::settings::get(cx);
        let cur = inv.currency.as_str();
        let m = |v: f64| format::money(v, cur);
        let cols = [
            flex_col(t("financeInvoices.preview.description")),
            end_col(t("financeInvoices.preview.qty"), 70.),
            end_col(t("financeInvoices.preview.price"), 130.),
            end_col(t("financeInvoices.preview.total"), 140.),
        ];
        let brand = common::parse_hex(&s.brand_color).unwrap_or(cx.theme().foreground);
        widgets::card(cx)
            .flex_1()
            .min_w(px(420.))
            .gap_4()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_xl()
                                    .font_bold()
                                    .text_color(brand)
                                    .text_start(cx)
                                    .child(s.company_name.clone()),
                            )
                            .child(widgets::muted(s.company_email.clone(), cx)),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_bold()
                                    .child(t("financeInvoices.preview.heading")),
                            )
                            .child(widgets::muted(format!("#{}", self.number()), cx)),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .gap_4()
                    .child(
                        v_flex()
                            .child(
                                widgets::muted(t("financeInvoices.preview.billTo"), cx).text_xs(),
                            )
                            .child(
                                div()
                                    .font_semibold()
                                    .text_start(cx)
                                    .child(inv.client_name.clone()),
                            )
                            .child(widgets::muted(inv.client_email.clone(), cx)),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .text_sm()
                            .child(format!(
                                "{}: {}",
                                t("financeInvoices.new.issued"),
                                common::day(&inv.issue_date)
                            ))
                            .child(format!(
                                "{}: {}",
                                t("financeInvoices.new.due"),
                                common::day(&inv.due_date)
                            )),
                    ),
            )
            .child(common::table(
                "inv-lines",
                &cols,
                inv.items
                    .iter()
                    .map(|it| {
                        common::table_row(
                            &cols,
                            vec![
                                common::text(it.description.clone()),
                                common::text(common::num_text(it.quantity)),
                                common::text(m(it.unit_price)),
                                common::strong(m(it.total)),
                            ],
                            cx,
                        )
                        .into_any_element()
                    })
                    .collect(),
                420.,
                cx,
            ))
            .child(
                v_flex().items_end().child(
                    div()
                        .w(px(300.))
                        .child(common::amount_line(
                            t("financeInvoices.preview.subtotal"),
                            m(inv.subtotal),
                            false,
                            None,
                            cx,
                        ))
                        .child(common::amount_line(
                            t("financeInvoices.preview.tax"),
                            m(inv.tax_amount),
                            false,
                            None,
                            cx,
                        ))
                        .when(inv.discount_amount > 0.0, |d| {
                            d.child(common::amount_line(
                                t("financeInvoices.preview.discount"),
                                format!("-{}", m(inv.discount_amount)),
                                false,
                                Some(cx.theme().warning),
                                cx,
                            ))
                        })
                        .child(common::amount_line(
                            t("financeInvoices.preview.total"),
                            m(inv.total),
                            true,
                            None,
                            cx,
                        )),
                ),
            )
            .when(!inv.notes.trim().is_empty(), |d| {
                d.child(
                    v_flex()
                        .child(widgets::muted(t("financeInvoices.preview.notes"), cx))
                        .child(div().text_sm().text_start(cx).child(inv.notes.clone())),
                )
            })
            .into_any_element()
    }

    fn side(&self, d: &GetInvoiceResponse, cx: &mut Context<Self>) -> AnyElement {
        let inv = &d.invoice;
        let m = |v: f64| format::money(v, &inv.currency);
        let summary = common::section(t("financeInvoices.detail.summary"), cx)
            .child(widgets::key_value(
                t("financeInvoices.detail.totalInvoiced"),
                m(inv.total),
                cx,
            ))
            .child(widgets::key_value(
                t("financeInvoices.detail.paid"),
                m(inv.amount_paid),
                cx,
            ))
            .child(common::amount_line(
                t("financeInvoices.detail.balanceDue"),
                m(inv.amount_due.max(0.0)),
                true,
                (inv.amount_due > 0.0).then(|| cx.theme().primary),
                cx,
            ));
        let history = common::section(t("financeInvoices.detail.history"), cx).children(
            if d.payments.is_empty() {
                vec![widgets::muted("—", cx).into_any_element()]
            } else {
                d.payments
                    .iter()
                    .map(|p| {
                        let label = [p.method.as_str(), p.reference.as_str()]
                            .iter()
                            .filter(|s| !s.is_empty())
                            .copied()
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let label = if label.is_empty() {
                            t("desktopFinance.payment.fallback")
                        } else {
                            label
                        };
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .gap_2()
                            .child(
                                v_flex()
                                    .child(div().text_sm().text_start(cx).child(label))
                                    .child(
                                        widgets::muted(common::day(&p.payment_date), cx).text_xs(),
                                    ),
                            )
                            .child(div().text_sm().child(format::money(
                                p.amount,
                                if p.currency.is_empty() {
                                    &inv.currency
                                } else {
                                    &p.currency
                                },
                            )))
                            .into_any_element()
                    })
                    .collect()
            },
        );
        let client = common::section(t("financeInvoices.detail.client"), cx)
            .child(
                div()
                    .font_semibold()
                    .text_start(cx)
                    .child(inv.client_name.clone()),
            )
            .child(widgets::muted(inv.client_email.clone(), cx));
        let status = InvoiceStatus::from_api(&inv.status);
        let can_change = can(cx, "finance:invoices:create") && status != InvoiceStatus::Cancelled;
        let project_id = inv.project_id.map(|p| p.get()).filter(|p| *p != 0);
        let project_name = project_id.map(|pid| {
            self.projects
                .as_ref()
                .and_then(|ps| ps.iter().find(|p| p.0 == pid).map(|p| p.1.clone()))
                .unwrap_or_else(|| {
                    t_args(
                        "financeInvoices.new.projectFallback",
                        &[("id", &pid.to_string())],
                    )
                })
        });
        let project =
            (project_name.is_some() || can_change).then(|| {
                let card = common::section(t("financeInvoices.detail.project"), cx);
                match &self.project_select {
                    Some(sel) => card
                        .child(widgets::field(
                            t("financeInvoices.detail.changeProject"),
                            Select::new(sel).disabled(self.saving),
                            None,
                            cx,
                        ))
                        .when(self.projects.as_ref().is_none_or(|p| p.is_empty()), |c| {
                            c.child(widgets::muted(
                                t("financeInvoices.new.noProjectsAvailable"),
                                cx,
                            ))
                        })
                        .child(
                            h_flex().flex_row_dir(cx).justify_end().child(
                                common::outline_button("project-cancel", t("financeCommon.cancel"))
                                    .disabled(self.saving)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.project_select = None;
                                        cx.notify();
                                    })),
                            ),
                        ),
                    None => card.child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div().text_sm().text_start(cx).child(
                                    project_name
                                        .clone()
                                        .unwrap_or_else(|| t("financeInvoices.new.noProject")),
                                ),
                            )
                            .when(can_change, |r| {
                                r.child(
                                    common::outline_button(
                                        "project-edit",
                                        t("financeInvoices.detail.changeProject"),
                                    )
                                    .icon(IconName::FolderKanban)
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.edit_project(window, cx),
                                    )),
                                )
                            }),
                    ),
                }
            });
        v_flex()
            .w(px(320.))
            .flex_none()
            .gap_4()
            .child(summary)
            .child(history)
            .child(client)
            .children(project)
            .into_any_element()
    }
}

impl Render for InvoiceDetailPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let number = self.number();
        let mut actions = vec![];
        let mut subtitle = None;
        if let Some(inv) = self.invoice().cloned() {
            let status = InvoiceStatus::from_api(&inv.status);
            let can_send = can(cx, "finance:invoices:send");
            subtitle = Some(SharedString::from(format!(
                "{} · {}",
                super::shared::invoice_status_label(status),
                format::money(inv.total, &inv.currency)
            )));
            actions.push(
                Button::new("pdf")
                    .outline()
                    .small()
                    .icon(IconName::Download)
                    .label(t("finance.pdf.download"))
                    .disabled(true)
                    .tooltip(t("finance.pdf.comingSoon"))
                    .into_any_element(),
            );
            if can(cx, "finance:invoices:create") {
                let id = self.id;
                actions.push(
                    common::outline_button("clone", t("desktopFinance.actions.clone"))
                        .icon(IconName::Copy)
                        .on_click(move |_, window, cx| {
                            notify::info(window, t("financeInvoices.detail.cloning"), cx);
                            navigate(format!("/finance/invoices/new?clone={id}"), cx)
                        })
                        .into_any_element(),
                );
            }
            if status != InvoiceStatus::Paid {
                actions.push(
                    common::outline_button("record-payment", t("finance.invoices.recordPayment"))
                        .icon(IconName::CreditCard)
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.open_payment(window, cx)))
                        .into_any_element(),
                );
            }
            if can_send {
                actions.push(
                    common::primary_button("send", t("finance.invoices.send"), IconName::Send)
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.confirm_send(window, cx)))
                        .into_any_element(),
                );
                if !matches!(status, InvoiceStatus::Paid | InvoiceStatus::Cancelled) {
                    actions.push(
                        Button::new("void")
                            .danger()
                            .small()
                            .icon(IconName::CircleX)
                            .label(t("finance.invoices.void"))
                            .disabled(self.saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.confirm_void(window, cx)),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        let title = if number.is_empty() {
            t("financeInvoices.detail.title")
        } else {
            format!("{} {number}", t("financeInvoices.detail.title"))
        };
        let header = back_header(
            t("financeNav.invoices"),
            "/finance/invoices",
            title,
            subtitle,
            actions,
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
        let ready = self.data.ready().cloned().map(|d| {
            let status = InvoiceStatus::from_api(&d.invoice.status);
            v_flex()
                .gap_3()
                .child(h_flex().flex_row_dir(cx).child(invoice_status_tag(status)))
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .flex_wrap()
                        .items_start()
                        .gap_4()
                        .child(self.preview(&d.invoice, cx))
                        .child(self.side(&d, cx)),
                )
                .into_any_element()
        });
        let body = common::show(
            &self.data,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        let _ = col("", 0.);
        widgets::page(
            "finance-invoice-detail",
            header,
            v_flex().gap_4().children(payment).child(body),
        )
    }
}

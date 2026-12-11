//! `/finance/invoices/new`: the four-step invoice wizard (client, items, tax
//! and notes, preview), with clone (`?clone=`), CRM client preselect
//! (`?client=`), Work project tag and signed-contract prefill (web
//! `NewInvoice.tsx`).

use super::invoice_detail::{load_projects, project_choices, WorkProject};
use super::shared::back_header;
use crate::api::SignedContract;
use crate::calc::{self, InvoiceStatus, LineItem};
use crate::common::{self, col, end_col, flex_col, Choice, ChoiceSelect};
use crate::settings::FinanceSettings;
use contracts::crm::customer::v1::{CustomerServiceClient, ListCustomersQuery};
use contracts::finance::invoices::v1::{
    CreateInvoiceRequest, InvoiceItem, InvoicesServiceClient, UpdateInvoiceStatusBody,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    select::{Select, SelectEvent, SelectState},
};
use rtylr_api::ApiError;
use rtylr_ui::prelude::*;

pub fn build(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    let clone = m.query("clone").and_then(|v| v.parse().ok());
    let client = m
        .query("client")
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    cx.new(|cx| NewInvoicePage::new(clone, client, window, cx))
        .into()
}

#[derive(Clone, Debug, PartialEq)]
struct Client {
    crm_id: Option<i64>,
    name: String,
    email: String,
}

struct Line {
    description: Entity<InputState>,
    quantity: Entity<InputState>,
    price: Entity<InputState>,
    tax: Entity<InputState>,
}

pub struct NewInvoicePage {
    step: usize,
    settings: FinanceSettings,
    clients: Loadable<Vec<(i64, String, String)>>,
    client: Option<Client>,
    client_select: ChoiceSelect,
    preselect: Option<String>,
    number: Entity<InputState>,
    issued: Entity<DatePickerState>,
    due: Entity<DatePickerState>,
    projects: Option<Vec<WorkProject>>,
    project: ChoiceSelect,
    contracts: Option<Vec<SignedContract>>,
    contract: ChoiceSelect,
    lines: Vec<Line>,
    discount: Entity<InputState>,
    discount_type: String,
    notes: Entity<TextareaState>,
    saving: bool,
    error: Option<String>,
    _subs: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
    _save: Option<Task<()>>,
}

const STEPS: [&str; 4] = [
    "desktopFinance.newInvoice.stepClient",
    "desktopFinance.newInvoice.stepItems",
    "desktopFinance.newInvoice.stepTax",
    "desktopFinance.newInvoice.stepPreview",
];

impl NewInvoicePage {
    fn new(
        clone: Option<i64>,
        preselect: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = crate::settings::get(cx);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let number = format!("{}-{:06}", settings.invoice_prefix, stamp % 1_000_000);
        let client_select =
            cx.new(|cx| SelectState::new(Vec::<Choice>::new(), None, window, cx).searchable(true));
        let mut p = Self {
            step: 0,
            clients: Loadable::Loading,
            client: None,
            client_select,
            preselect: if clone.is_some() { None } else { preselect },
            number: common::input(window, cx, "", number),
            issued: common::date_field(window, cx, &common::today()),
            due: common::date_field(window, cx, &common::days_from_today(30)),
            projects: None,
            project: common::select(window, cx, project_choices(&[], None), Some("0")),
            contracts: None,
            contract: common::select(window, cx, vec![], None),
            lines: vec![],
            discount: common::input(window, cx, "0", "0"),
            discount_type: "none".into(),
            notes: common::textarea(window, cx, settings.invoice_notes.clone()),
            settings,
            saving: false,
            error: None,
            _subs: vec![],
            _tasks: vec![],
            _save: None,
        };
        p.add_line(None, window, cx);
        let sub = cx.subscribe_in(
            &p.client_select,
            window,
            |this, _, ev: &SelectEvent<Vec<Choice>>, _, cx| {
                if let SelectEvent::Confirm(Some(v)) = ev {
                    this.pick_client(v, cx);
                }
            },
        );
        p._subs.push(sub);
        let sub = cx.subscribe_in(
            &p.contract,
            window,
            |this, _, ev: &SelectEvent<Vec<Choice>>, window, cx| {
                if let SelectEvent::Confirm(Some(v)) = ev {
                    this.prefill_contract(v, window, cx);
                }
            },
        );
        p._subs.push(sub);
        let sub = cx.subscribe(&p.discount, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                if this.discount_value(cx) > 0.0 && this.discount_type == "none" {
                    this.discount_type = "fixed".into();
                }
                cx.notify();
            }
        });
        p._subs.push(sub);
        p.load_clients(window, cx);
        p._tasks.push(spawn_api_in(
            window,
            cx,
            |c| Ok(load_projects(c)),
            |this, r: Result<_, ApiError>, window, cx| {
                this.projects = r.ok().flatten();
                let keep = common::selected(&this.project, cx);
                let current = keep.as_deref().and_then(|v| v.parse().ok());
                common::set_choices(
                    &this.project,
                    project_choices(this.projects.as_deref().unwrap_or_default(), current),
                    keep,
                    window,
                    cx,
                );
            },
        ));
        p._tasks.push(spawn_api_in(
            window,
            cx,
            |c| Ok(crate::api::signed_contracts(c)),
            |this, r: Result<_, ApiError>, window, cx| {
                this.contracts = r.ok().flatten().filter(|l| !l.is_empty());
                let items = this
                    .contracts
                    .iter()
                    .flatten()
                    .map(|c| Choice::new(c.id.clone(), contract_label(c)))
                    .collect();
                common::set_choices(&this.contract, items, None, window, cx);
            },
        ));
        if let Some(id) = clone {
            p._tasks.push(spawn_api_in(
                window,
                cx,
                move |c| InvoicesServiceClient(c).get_invoice(id),
                |this, r, window, cx| match r {
                    Ok(src) => this.apply_clone(src.invoice, window, cx),
                    Err(e) => notify::api_error(window, &e, cx),
                },
            ));
        }
        p
    }

    fn load_clients(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clients = Loadable::Loading;
        self._tasks.push(spawn_api_in(
            window,
            cx,
            |c| CustomerServiceClient(c).list_customers(&ListCustomersQuery::default()),
            |this, r, window, cx| {
                this.clients = r
                    .map(|r| {
                        r.customers
                            .into_iter()
                            .map(|c| {
                                (
                                    c.id.get(),
                                    format!("{} {}", c.first_name, c.last_name)
                                        .trim()
                                        .to_string(),
                                    c.email,
                                )
                            })
                            .collect()
                    })
                    .into();
                let items: Vec<Choice> = this
                    .clients
                    .ready()
                    .into_iter()
                    .flatten()
                    .map(|(id, n, e)| {
                        Choice::new(
                            id.to_string(),
                            if e.is_empty() {
                                n.clone()
                            } else {
                                format!("{n} · {e}")
                            },
                        )
                    })
                    .collect();
                common::set_choices(&this.client_select, items, None, window, cx);
                if let Some(pre) = this.preselect.take() {
                    common::set_choices(
                        &this.client_select,
                        this.client_choices(),
                        Some(pre.clone()),
                        window,
                        cx,
                    );
                    this.pick_client(&pre, cx);
                }
            },
        ));
    }

    fn client_choices(&self) -> Vec<Choice> {
        self.clients
            .ready()
            .into_iter()
            .flatten()
            .map(|(id, n, e)| {
                Choice::new(
                    id.to_string(),
                    if e.is_empty() {
                        n.clone()
                    } else {
                        format!("{n} · {e}")
                    },
                )
            })
            .collect()
    }

    fn pick_client(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some((cid, name, email)) = self
            .clients
            .ready()
            .and_then(|l| l.iter().find(|c| c.0.to_string() == id))
        {
            self.client = Some(Client {
                crm_id: Some(*cid),
                name: name.clone(),
                email: email.clone(),
            });
            cx.notify();
        }
    }

    fn add_line(&mut self, item: Option<LineItem>, window: &mut Window, cx: &mut Context<Self>) {
        let item = item.unwrap_or(LineItem {
            description: String::new(),
            quantity: 1.0,
            unit_price: 0.0,
            tax_rate: self.settings.default_tax_rate,
        });
        let line = Line {
            description: common::input(
                window,
                cx,
                t("financeCommon.description"),
                item.description,
            ),
            quantity: common::input(window, cx, "1", common::num_text(item.quantity)),
            price: common::input(
                window,
                cx,
                "0.00",
                if item.unit_price == 0.0 {
                    String::new()
                } else {
                    common::num_text(item.unit_price)
                },
            ),
            tax: common::input(window, cx, "0", common::num_text(item.tax_rate)),
        };
        for e in [&line.description, &line.quantity, &line.price, &line.tax] {
            self._subs
                .push(cx.subscribe(e, |_, _, _: &InputEvent, cx| cx.notify()));
        }
        self.lines.push(line);
        cx.notify();
    }

    fn set_lines(&mut self, items: Vec<LineItem>, window: &mut Window, cx: &mut Context<Self>) {
        self.lines.clear();
        for it in items {
            self.add_line(Some(it), window, cx);
        }
    }

    fn items(&self, cx: &App) -> Vec<LineItem> {
        self.lines
            .iter()
            .map(|l| LineItem {
                description: common::value(&l.description, cx),
                quantity: calc::parse_amount(&common::value(&l.quantity, cx)).unwrap_or(0.0),
                unit_price: calc::parse_amount(&common::value(&l.price, cx)).unwrap_or(0.0),
                tax_rate: calc::parse_amount(&common::value(&l.tax, cx))
                    .unwrap_or(0.0)
                    .max(0.0),
            })
            .collect()
    }

    fn discount_value(&self, cx: &App) -> f64 {
        calc::parse_amount(&common::value(&self.discount, cx))
            .unwrap_or(0.0)
            .max(0.0)
    }

    fn apply_clone(
        &mut self,
        src: contracts::finance::invoices::v1::InvoiceDetail,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.client = Some(Client {
            crm_id: None,
            name: src.client_name.clone(),
            email: src.client_email.clone(),
        });
        common::set_date(&self.issued, &src.issue_date, window, cx);
        common::set_date(&self.due, &src.due_date, window, cx);
        common::set_value(
            &self.number,
            if src.invoice_number.is_empty() {
                src.id.to_string()
            } else {
                src.invoice_number.clone()
            },
            window,
            cx,
        );
        let rate = self.settings.default_tax_rate;
        self.set_lines(
            src.items
                .iter()
                .map(|i| LineItem {
                    description: i.description.clone(),
                    quantity: i.quantity,
                    unit_price: i.unit_price,
                    tax_rate: if i.tax_rate.is_finite() {
                        i.tax_rate
                    } else {
                        rate
                    },
                })
                .collect(),
            window,
            cx,
        );
        let notes = if src.notes.is_empty() {
            self.settings.invoice_notes.clone()
        } else {
            src.notes.clone()
        };
        self.notes
            .update(cx, |s, cx| s.set_value(notes, window, cx));
        common::set_value(
            &self.discount,
            common::num_text(src.discount_value),
            window,
            cx,
        );
        self.discount_type = if matches!(src.discount_type.as_str(), "percentage" | "fixed") {
            src.discount_type.clone()
        } else {
            "none".into()
        };
        if let Some(pid) = src.project_id.map(|p| p.get()) {
            common::set_choices(
                &self.project,
                project_choices(self.projects.as_deref().unwrap_or_default(), Some(pid)),
                Some(pid.to_string()),
                window,
                cx,
            );
        }
        cx.notify();
    }

    fn prefill_contract(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self
            .contracts
            .iter()
            .flatten()
            .find(|c| c.id == id)
            .cloned()
        else {
            return;
        };
        let desc = if c.plan.trim().is_empty() {
            t("finance.invoices.contractLine")
        } else {
            c.plan.trim().to_string()
        };
        self.set_lines(
            vec![LineItem {
                description: desc,
                quantity: 1.0,
                unit_price: c.value,
                tax_rate: self.settings.default_tax_rate,
            }],
            window,
            cx,
        );
        let signed = if c.signed_at.is_empty() {
            String::new()
        } else {
            format!(" ({})", c.signed_at)
        };
        let notes = format!(
            "{}{signed}\n{}",
            t_args("desktopFinance.newInvoice.prefilledNote", &[("id", &c.id)]),
            self.settings.invoice_notes
        );
        self.notes
            .update(cx, |s, cx| s.set_value(notes, window, cx));
    }

    fn can_proceed(&self, cx: &App) -> bool {
        match self.step {
            0 => self.client.is_some(),
            1 => calc::lines_valid(&self.items(cx)),
            _ => true,
        }
    }

    fn save(&mut self, status: InvoiceStatus, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(client) = self.client.clone() else {
            notify::error(window, t("financeInvoices.new.selectClientFirst"), cx);
            return;
        };
        let items = self.items(cx);
        let discount = self.discount_value(cx);
        let issue_date = common::date_value(&self.issued, cx);
        let due_date = common::date_value(&self.due, cx);
        if issue_date.is_empty() || due_date.is_empty() {
            self.error = Some(t("desktopFinance.validation.dates"));
            cx.notify();
            return;
        }
        let project_id = common::selected(&self.project, cx)
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v != 0);
        let body = CreateInvoiceRequest {
            customer_id: client.crm_id.map(Into::into),
            project_id: project_id.map(Into::into),
            client_name: client.name,
            client_email: client.email,
            issue_date,
            due_date,
            currency: self.settings.currency.clone(),
            discount_type: if discount > 0.0 && self.discount_type != "none" {
                self.discount_type.clone()
            } else {
                "fixed".into()
            },
            discount_value: discount,
            tax_rate: self.settings.default_tax_rate,
            notes: common::text_value(&self.notes, cx),
            items: items
                .iter()
                .enumerate()
                .map(|(i, it)| InvoiceItem {
                    description: it.description.clone(),
                    quantity: it.quantity,
                    unit: "item".into(),
                    unit_price: it.unit_price,
                    tax_rate: it.tax_rate,
                    discount_pct: 0.0,
                    sort_order: (i as i64).into(),
                    total: it.quantity * it.unit_price,
                })
                .collect(),
            ..Default::default()
        };
        let number = common::value(&self.number, cx);
        self.saving = true;
        self.error = None;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let created = InvoicesServiceClient(c).create_invoice(&body)?;
                let sent = (status == InvoiceStatus::Sent).then(|| {
                    InvoicesServiceClient(c).update_invoice_status(
                        created.invoice.id,
                        &UpdateInvoiceStatusBody {
                            status: "sent".into(),
                        },
                    )
                });
                Ok(sent.map(|r| r.map(|_| ())))
            },
            move |this, r, window, cx| match r {
                Ok(None) => {
                    notify::success(
                        window,
                        t_args("desktopFinance.newInvoice.savedDraft", &[("id", &number)]),
                        cx,
                    );
                    navigate("/finance/invoices", cx);
                }
                Ok(Some(Ok(()))) => {
                    notify::success(
                        window,
                        t_args("desktopFinance.newInvoice.savedSent", &[("id", &number)]),
                        cx,
                    );
                    navigate("/finance/invoices", cx);
                }
                Ok(Some(Err(e))) => {
                    let msg = e.server_message().map(str::to_string).unwrap_or_else(|| {
                        t_args("desktopFinance.newInvoice.sentFailed", &[("id", &number)])
                    });
                    notify::error(window, msg, cx);
                    navigate("/finance/invoices", cx);
                }
                Err(e) => {
                    this.saving = false;
                    notify::error(
                        window,
                        e.server_message()
                            .map(str::to_string)
                            .unwrap_or_else(|| t("finance.invoices.createFailed")),
                        cx,
                    );
                }
            },
        ));
    }

    fn render_client_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let picker: AnyElement = match &self.clients {
            Loadable::Failed(_) => h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(widgets::muted(t("finance.clients.loadError"), cx))
                .child(
                    common::outline_button("clients-retry", t("finance.clients.retry"))
                        .on_click(cx.listener(|this, _, window, cx| this.load_clients(window, cx))),
                )
                .into_any_element(),
            Loadable::Ready(list) if list.is_empty() => {
                widgets::muted(t("finance.clients.none"), cx).into_any_element()
            }
            _ => Select::new(&self.client_select)
                .placeholder(
                    self.client
                        .as_ref()
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| t("desktopFinance.newInvoice.selectClient")),
                )
                .search_placeholder(t("finance.clients.search"))
                .into_any_element(),
        };
        v_flex()
            .gap_4()
            .child(widgets::field(
                t("financeInvoices.new.client"),
                picker,
                None,
                cx,
            ))
            .when_some(self.client.as_ref(), |d, c| {
                d.child(widgets::muted(format!("{} {}", c.name, c.email), cx))
            })
            .child(common::form_row(
                vec![
                    widgets::field(
                        t("financeInvoices.new.number"),
                        Input::new(&self.number),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(
                        t("financeInvoices.new.issued"),
                        DatePicker::new(&self.issued),
                        None,
                        cx,
                    )
                    .into_any_element(),
                    widgets::field(
                        t("financeInvoices.new.due"),
                        DatePicker::new(&self.due),
                        None,
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            ))
            .child(widgets::field_hint(
                t("financeInvoices.new.project"),
                Select::new(&self.project)
                    .disabled(self.projects.as_ref().is_none_or(|p| p.is_empty())),
                if self.projects.as_ref().is_none_or(|p| p.is_empty()) {
                    t("financeInvoices.new.noProjectsAvailable")
                } else {
                    t("financeInvoices.new.projectHint")
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_items_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let currency = self.settings.currency.clone();
        let cols = [
            flex_col(t("financeInvoices.preview.description")),
            col(t("financeInvoices.preview.qty"), 90.),
            col(t("financeInvoices.preview.price"), 130.),
            col(t("desktopFinance.newInvoice.taxPct"), 90.),
            end_col(t("financeInvoices.preview.total"), 130.),
            col("", 50.),
        ];
        let items = self.items(cx);
        let rows = self
            .lines
            .iter()
            .zip(items.iter())
            .enumerate()
            .map(|(i, (l, it))| {
                common::table_row(
                    &cols,
                    vec![
                        Input::new(&l.description).into_any_element(),
                        Input::new(&l.quantity).into_any_element(),
                        Input::new(&l.price).into_any_element(),
                        Input::new(&l.tax).into_any_element(),
                        common::strong(format::money(calc::line_total(it), &currency)),
                        Button::new(SharedString::from(format!("rm-{i}")))
                            .ghost()
                            .small()
                            .icon(IconName::Trash)
                            .tooltip(t("financeInvoices.lineItem.remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.lines.len() {
                                    this.lines.remove(i);
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    ],
                    cx,
                )
                .into_any_element()
            })
            .collect();
        v_flex()
            .gap_3()
            .when(self.contracts.is_some(), |d| {
                d.child(widgets::field(
                    t("finance.invoices.prefillFromContract"),
                    Select::new(&self.contract).placeholder(t("finance.invoices.chooseContract")),
                    None,
                    cx,
                ))
            })
            .child(common::table("line-items", &cols, rows, 640., cx))
            .child(
                h_flex().flex_row_dir(cx).child(
                    common::outline_button("add-line", t("desktopFinance.newInvoice.addLine"))
                        .icon(IconName::Plus)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.add_line(None, window, cx)),
                        ),
                ),
            )
            .into_any_element()
    }

    fn breakdown(&self, cx: &App) -> AnyElement {
        let cur = self.settings.currency.as_str();
        let b = calc::breakdown(
            &self.items(cx),
            self.discount_value(cx),
            &self.discount_type,
        );
        widgets::card(cx)
            .child(common::amount_line(
                t("financeCommon.subtotal"),
                format::money(b.subtotal, cur),
                false,
                None,
                cx,
            ))
            .children(b.buckets.iter().map(|bk| {
                common::amount_line(
                    t_args(
                        "desktopFinance.newInvoice.taxBucket",
                        &[
                            ("rate", &format::number(bk.rate, 1)),
                            ("amount", &format::money(bk.taxable, cur)),
                        ],
                    ),
                    format::money(bk.tax, cur),
                    false,
                    Some(cx.theme().muted_foreground),
                    cx,
                )
            }))
            .when(b.discount > 0.0, |d| {
                d.child(common::amount_line(
                    t("financeCommon.discount"),
                    format!("-{}", format::money(b.discount, cur)),
                    false,
                    Some(cx.theme().warning),
                    cx,
                ))
            })
            .child(common::amount_line(
                t("financeCommon.total"),
                format::money(b.total, cur),
                true,
                None,
                cx,
            ))
            .into_any_element()
    }

    fn preview(&self, cx: &App) -> AnyElement {
        let cur = self.settings.currency.as_str();
        let items = self.items(cx);
        let brand = common::parse_hex(&self.settings.brand_color).unwrap_or(cx.theme().foreground);
        let cols = [
            flex_col(t("financeInvoices.preview.description")),
            end_col(t("financeInvoices.preview.qty"), 60.),
            end_col(t("financeInvoices.preview.price"), 110.),
            end_col(t("financeInvoices.preview.total"), 120.),
        ];
        widgets::card(cx)
            .flex_1()
            .min_w(px(420.))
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
                                    .child(self.settings.company_name.clone()),
                            )
                            .child(widgets::muted(self.settings.company_email.clone(), cx)),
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
                            .child(widgets::muted(
                                format!("#{}", common::value(&self.number, cx)),
                                cx,
                            )),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .child(
                        v_flex()
                            .child(
                                widgets::muted(t("financeInvoices.preview.billTo"), cx).text_xs(),
                            )
                            .child(
                                div().font_semibold().text_start(cx).child(
                                    self.client
                                        .as_ref()
                                        .map(|c| c.name.clone())
                                        .unwrap_or_default(),
                                ),
                            )
                            .child(widgets::muted(
                                self.client
                                    .as_ref()
                                    .map(|c| c.email.clone())
                                    .unwrap_or_default(),
                                cx,
                            )),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .text_sm()
                            .child(format!(
                                "{}: {}",
                                t("financeInvoices.new.issued"),
                                common::day(&common::date_value(&self.issued, cx))
                            ))
                            .child(format!(
                                "{}: {}",
                                t("financeInvoices.new.due"),
                                common::day(&common::date_value(&self.due, cx))
                            )),
                    ),
            )
            .child(common::table(
                "preview-lines",
                &cols,
                items
                    .iter()
                    .map(|it| {
                        common::table_row(
                            &cols,
                            vec![
                                common::text(it.description.clone()),
                                common::text(common::num_text(it.quantity)),
                                common::text(format::money(it.unit_price, cur)),
                                common::strong(format::money(it.quantity * it.unit_price, cur)),
                            ],
                            cx,
                        )
                        .into_any_element()
                    })
                    .collect(),
                400.,
                cx,
            ))
            .child(self.breakdown(cx))
            .child(
                div()
                    .text_sm()
                    .text_start(cx)
                    .child(common::text_value(&self.notes, cx)),
            )
            .into_any_element()
    }
}

fn contract_label(c: &SignedContract) -> String {
    let plan = if c.plan.is_empty() {
        t("finance.invoices.contractLine")
    } else {
        c.plan.clone()
    };
    let value = t_args(
        &format!("finance.invoices.contractValue.{}", c.billing),
        &[("amount", &common::num_text(c.value))],
    );
    let signed = if c.signed_at.is_empty() {
        String::new()
    } else {
        format!(" ({})", c.signed_at)
    };
    format!("{plan} — {value}{signed}")
}

impl Render for NewInvoicePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.step;
        let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
        let stepper = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_2()
                .items_center()
                .children(STEPS.iter().enumerate().map(|(i, key)| {
                    Button::new(SharedString::from(format!("step-{i}")))
                        .small()
                        .label(format!("{}. {}", i + 1, t(key)))
                        .when(i == step, |b| b.primary())
                        .when(i != step, |b| b.ghost())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.step = i;
                            cx.notify();
                        }))
                })),
        );
        let content = match step {
            0 => self.render_client_step(cx),
            1 => self.render_items_step(cx),
            2 => v_flex()
                .gap_4()
                .child(self.breakdown(cx))
                .child(widgets::field(
                    t("financeInvoices.new.discount"),
                    Input::new(&self.discount),
                    None,
                    cx,
                ))
                .child(widgets::field(
                    t("financeInvoices.new.notes"),
                    Textarea::new(&self.notes).h(px(110.)),
                    None,
                    cx,
                ))
                .into_any_element(),
            _ => widgets::muted(t("desktopFinance.newInvoice.reviewHint"), cx).into_any_element(),
        };
        let main = widgets::card(cx).flex_1().min_w(px(360.)).child(content);
        let grid = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .items_start()
            .gap_4()
            .child(main)
            .when(step == 3, |d| d.child(self.preview(cx)));
        let can_next = self.can_proceed(cx);
        let footer = h_flex()
            .flex_row_dir(cx)
            .justify_between()
            .child(
                common::outline_button(
                    "wizard-back",
                    if step == 0 {
                        t("financeCommon.cancel")
                    } else {
                        t("financeCommon.back")
                    },
                )
                .icon(if rtl {
                    IconName::ArrowRight
                } else {
                    IconName::ArrowLeft
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.step == 0 {
                        navigate("/finance/invoices", cx);
                    } else {
                        this.step -= 1;
                        cx.notify();
                    }
                })),
            )
            .child(if step < STEPS.len() - 1 {
                Button::new("wizard-next")
                    .primary()
                    .small()
                    .label(t("financeCommon.next"))
                    .disabled(!can_next)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.step += 1;
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(
                        common::outline_button(
                            "save-draft",
                            if self.saving {
                                t("finance.invoices.saving")
                            } else {
                                t("financeInvoices.new.saveDraft")
                            },
                        )
                        .icon(IconName::Save)
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save(InvoiceStatus::Draft, window, cx)
                        })),
                    )
                    .child(
                        Button::new("save-send")
                            .primary()
                            .small()
                            .label(if self.saving {
                                t("finance.invoices.saving")
                            } else {
                                t("financeInvoices.new.saveAndSend")
                            })
                            .loading(self.saving)
                            .disabled(self.saving)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save(InvoiceStatus::Sent, window, cx)
                            })),
                    )
                    .into_any_element()
            });
        widgets::page(
            "finance-new-invoice",
            back_header(
                t("financeNav.invoices"),
                "/finance/invoices",
                t("financeInvoices.new.title"),
                None,
                vec![],
                cx,
            ),
            v_flex()
                .gap_4()
                .child(stepper)
                .child(grid)
                .children(self.error.clone().map(|e| widgets::inline_error(e, cx)))
                .child(footer),
        )
    }
}

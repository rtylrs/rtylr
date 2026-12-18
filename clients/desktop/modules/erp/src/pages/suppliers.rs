//! `/erp/suppliers`: supplier cards, scorecards with Finance bill history,
//! and create/edit/delete (web `Suppliers.tsx`).

use super::purchasing::{all_suppliers, csv_field, save_file};
use crate::common;
use contracts::erp::supplier::v1::{
    CreateSupplierRequest, ListSuppliersQuery, Supplier, SupplierServiceClient, UpdateSupplierBody,
};
use contracts::finance::bill::v1::{Bill, BillServiceClient, ListBillsQuery};
use gpui_kit::component::Icon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    switch::Switch,
};
use rtylr_api::ApiError;
use rtylr_ui::prelude::*;
use std::collections::{HashMap, HashSet};

/// Bills per supplier id; `None` when that supplier's bills failed to load.
type BillsByVendor = Vec<(i64, Option<Vec<Bill>>)>;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SuppliersPage::new(window, cx)).into()
}

const PAGE_SIZE: i32 = 50;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SupplierDraft {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub city: String,
    pub country: String,
    pub address: String,
}

/// The web requires name, email, city and country; the error is a key.
pub(crate) fn validate(d: &SupplierDraft) -> Result<SupplierDraft, &'static str> {
    let d = SupplierDraft {
        name: d.name.trim().into(),
        email: d.email.trim().into(),
        phone: d.phone.trim().into(),
        city: d.city.trim().into(),
        country: d.country.trim().into(),
        address: d.address.trim().into(),
    };
    if d.name.is_empty() || d.email.is_empty() || d.city.is_empty() || d.country.is_empty() {
        return Err("erp.suppliers.requiredFields");
    }
    Ok(d)
}

fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

fn location(s: &Supplier) -> String {
    [s.city.as_str(), s.country.as_str()]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(", ")
}

struct SupplierForm {
    /// The supplier being edited; `None` creates one.
    editing: Option<Supplier>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    phone: Entity<InputState>,
    city: Entity<InputState>,
    country: Entity<InputState>,
    address: Entity<InputState>,
    active: bool,
    error: Option<String>,
}

pub struct SuppliersPage {
    page: usize,
    suppliers: Loadable<(Vec<Supplier>, bool)>,
    all: Loadable<Vec<Supplier>>,
    scorecards: bool,
    /// Finance bills per supplier; `None` when Finance is absent or failed,
    /// which hides the panel rather than claiming no bills.
    bills: HashMap<i64, Option<Vec<Bill>>>,
    open_bills: HashSet<i64>,
    form: Option<SupplierForm>,
    saving: bool,
    _load: Option<Task<()>>,
    _all: Option<Task<()>>,
    _bills: Option<Task<()>>,
    _save: Option<Task<()>>,
    _currency: Option<Task<()>>,
}

impl SuppliersPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            page: 1,
            suppliers: Loadable::Loading,
            all: Loadable::Loading,
            scorecards: false,
            bills: HashMap::new(),
            open_bills: HashSet::new(),
            form: None,
            saving: false,
            _load: None,
            _all: None,
            _bills: None,
            _save: None,
            _currency: None,
        };
        page._currency = common::ensure_currency(cx);
        page.reload(cx);
        page
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
        self.all = Loadable::Loading;
        self._all = Some(spawn_api(cx, all_suppliers, |this, r, _| {
            this.all = r.into()
        }));
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.suppliers = Loadable::Loading;
        let page = self.page as i32;
        self._load = Some(spawn_api(
            cx,
            move |c| {
                let r = SupplierServiceClient(c).list_suppliers(&ListSuppliersQuery {
                    page: Some(page),
                    page_size: Some(PAGE_SIZE),
                })?;
                Ok((r.suppliers, r.has_more))
            },
            |this, r, cx| {
                this.suppliers = r.into();
                if this.scorecards {
                    this.load_bills(cx);
                }
            },
        ));
    }

    fn load_bills(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .suppliers
            .ready()
            .map(|(s, _)| {
                s.iter()
                    .map(|s| s.id.get())
                    .filter(|id| !self.bills.contains_key(id))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        self._bills = Some(spawn_api(
            cx,
            move |c| {
                Ok(ids
                    .into_iter()
                    .map(|id| {
                        let bills = BillServiceClient(c)
                            .list_bills(&ListBillsQuery {
                                supplier_id: Some(id.into()),
                                purchase_order_id: None,
                                page: Some(1),
                                page_size: Some(50),
                            })
                            .map(|r| r.bills)
                            .ok();
                        (id, bills)
                    })
                    .collect::<Vec<_>>())
            },
            |this, r: Result<BillsByVendor, ApiError>, _| {
                if let Ok(found) = r {
                    this.bills.extend(found);
                }
            },
        ));
    }

    fn toggle_scorecards(&mut self, cx: &mut Context<Self>) {
        self.scorecards = !self.scorecards;
        if self.scorecards {
            self.load_bills(cx);
        }
        cx.notify();
    }

    fn open_form(
        &mut self,
        editing: Option<Supplier>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = editing.clone().unwrap_or_default();
        self.form = Some(SupplierForm {
            name: common::input(window, cx, t("erp.suppliers.companyName"), s.name.clone()),
            email: common::input(window, cx, t("erp.suppliers.email"), s.email.clone()),
            phone: common::input(window, cx, t("erp.suppliers.phone"), s.phone.clone()),
            city: common::input(window, cx, t("erp.suppliers.city"), s.city.clone()),
            country: common::input(window, cx, t("erp.suppliers.country"), s.country.clone()),
            address: common::input(window, cx, t("erp.suppliers.address"), s.address.clone()),
            active: editing.as_ref().map(|s| s.is_active).unwrap_or(true),
            editing,
            error: None,
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let draft = SupplierDraft {
            name: common::value(&form.name, cx),
            email: common::value(&form.email, cx),
            phone: common::value(&form.phone, cx),
            city: common::value(&form.city, cx),
            country: common::value(&form.country, cx),
            address: common::value(&form.address, cx),
        };
        let d = match validate(&draft) {
            Ok(d) => d,
            Err(key) => {
                form.error = Some(t(key));
                cx.notify();
                return;
            }
        };
        let active = form.active;
        self.saving = true;
        match form.editing.clone() {
            None => {
                let body = CreateSupplierRequest {
                    name: d.name,
                    email: d.email,
                    phone: d.phone,
                    address: d.address,
                    city: d.city,
                    country: d.country,
                    is_active: true,
                    ..Default::default()
                };
                self._save = Some(spawn_api_in(
                    window,
                    cx,
                    move |c| SupplierServiceClient(c).create_supplier(&body).map(|_| ()),
                    |this, r, window, cx| this.saved(r, t("erp.suppliers.created"), window, cx),
                ));
            }
            Some(s) => {
                // Fields the form doesn't show are sent back unchanged.
                let body = UpdateSupplierBody {
                    name: d.name,
                    email: d.email,
                    phone: d.phone,
                    address: d.address,
                    city: d.city,
                    country: d.country,
                    is_active: active,
                    notes: s.notes,
                    payment_terms: s.payment_terms,
                    tax_id: s.tax_id,
                };
                let id = s.id.get();
                self._save = Some(spawn_api_in(
                    window,
                    cx,
                    move |c| {
                        let v = serde_json::to_value(&body)
                            .map_err(|e| ApiError::Encode(e.to_string()))?;
                        SupplierServiceClient(c).update_supplier(id, &v).map(|_| ())
                    },
                    |this, r, window, cx| this.saved(r, t("erp.supplierUpdated"), window, cx),
                ));
            }
        }
    }

    fn saved(
        &mut self,
        r: Result<(), ApiError>,
        msg: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match r {
            Ok(()) => {
                notify::success(window, msg, cx);
                self.form = None;
                self.reload(cx);
            }
            Err(e) => notify::api_error(window, &e, cx),
        }
    }

    fn confirm_delete(&mut self, s: &Supplier, window: &mut Window, cx: &mut Context<Self>) {
        let id = s.id.get();
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("desktopErp.suppliers.confirmDeleteTitle"),
            t_args(
                "desktopErp.suppliers.confirmDeleteBody",
                &[("name", &s.name)],
            ),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this._save = Some(spawn_api_in(
                        window,
                        cx,
                        move |c| SupplierServiceClient(c).delete_supplier(id).map(|_| ()),
                        |this, r, window, cx| match r {
                            Ok(()) => {
                                notify::success(window, t("erp.supplierDeleted"), cx);
                                this.reload(cx);
                            }
                            Err(e) => notify::api_error(window, &e, cx),
                        },
                    ));
                });
            },
        );
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(all) = self.all.ready() else {
            notify::info(window, t("common.loading"), cx);
            return;
        };
        let mut csv = String::from("id,name,email,phone,city,country,status");
        for s in all {
            let status = if s.is_active { "Active" } else { "Inactive" };
            let row = [
                s.id.get().to_string(),
                s.name.clone(),
                s.email.clone(),
                s.phone.clone(),
                s.city.clone(),
                s.country.clone(),
                status.into(),
            ];
            csv.push('\n');
            csv.push_str(
                &row.iter()
                    .map(|f| csv_field(f))
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        self._save = Some(save_file("suppliers.csv", csv, window, cx));
    }

    fn render_form(&self, form: &SupplierForm, cx: &mut Context<Self>) -> AnyElement {
        let editing = form.editing.is_some();
        let field = |key: &str, input: &Entity<InputState>| {
            widgets::field(t(key), Input::new(input), None, cx).into_any_element()
        };
        widgets::card(cx)
            .max_w(px(640.))
            .child(widgets::section_title(
                if editing {
                    t("desktopErp.suppliers.edit")
                } else {
                    t("erp.suppliers.newSupplier")
                },
                cx,
            ))
            .when_some(form.error.clone(), |c, e| {
                c.child(widgets::inline_error(e, cx))
            })
            .child(common::form_row(
                vec![
                    field("erp.suppliers.companyName", &form.name),
                    field("erp.suppliers.email", &form.email),
                ],
                cx,
            ))
            .child(common::form_row(
                vec![
                    field("erp.suppliers.phone", &form.phone),
                    field("erp.suppliers.address", &form.address),
                ],
                cx,
            ))
            .child(common::form_row(
                vec![
                    field("erp.suppliers.city", &form.city),
                    field("erp.suppliers.country", &form.country),
                ],
                cx,
            ))
            .when(editing, |c| {
                c.child(
                    Switch::new("supplier-active")
                        .label(t("desktopErp.suppliers.active"))
                        .checked(form.active)
                        .on_click(cx.listener(|this, v: &bool, _, cx| {
                            if let Some(f) = this.form.as_mut() {
                                f.active = *v;
                            }
                            cx.notify();
                        })),
                )
            })
            .child(common::form_actions(
                self.saving,
                if editing {
                    t("common.save")
                } else {
                    t("erp.common.create")
                },
                cx.listener(|this, _, _, cx| {
                    this.form = None;
                    cx.notify();
                }),
                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                cx,
            ))
            .into_any_element()
    }

    fn active_tag(active: bool) -> AnyElement {
        if active {
            widgets::status_tag(t("desktopErp.suppliers.active"), Tone::Success).into_any_element()
        } else {
            widgets::status_tag(t("desktopErp.suppliers.inactive"), Tone::Neutral)
                .into_any_element()
        }
    }

    fn render_scorecard(&self, s: &Supplier, cx: &mut Context<Self>) -> AnyElement {
        let id = s.id.get();
        let detail = |icon: IconName, label: String, value: String| {
            v_flex()
                .flex_1()
                .min_w(px(160.))
                .gap_1()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_1()
                        .items_center()
                        .child(Icon::new(icon).size_3().text_color(cx.theme().primary))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .truncate()
                        .text_start(cx)
                        .child(if value.is_empty() { "-".into() } else { value }),
                )
        };
        let bills = match self.bills.get(&id) {
            Some(Some(b)) if !b.is_empty() => {
                let open = self.open_bills.contains(&id);
                let currency = common::currency(cx);
                let rtl = gpui_kit::base::LayoutDirection::global(cx).is_rtl();
                let chevron = if open {
                    IconName::ChevronDown
                } else if rtl {
                    IconName::ChevronLeft
                } else {
                    IconName::ChevronRight
                };
                let count = b.len();
                Some(
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex().flex_row_dir(cx).child(
                                Button::new(SharedString::from(format!("bills-{id}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(chevron)
                                    .label(t_count(
                                        "erp.supplierBills",
                                        count as i64,
                                        &[("count", &count.to_string())],
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.open_bills.remove(&id) {
                                            this.open_bills.insert(id);
                                        }
                                        cx.notify();
                                    })),
                            ),
                        )
                        .when(open, |c| {
                            c.child(
                                widgets::indent(cx)
                                    .children(b.iter().take(10).map(|bill| {
                                        let cur = if bill.currency.is_empty() {
                                            currency.clone()
                                        } else {
                                            bill.currency.clone()
                                        };
                                        h_flex()
                                            .flex_row_dir(cx)
                                            .justify_between()
                                            .text_xs()
                                            .child(
                                                div()
                                                    .when(bill.status == "unpaid", |d| {
                                                        d.font_semibold()
                                                    })
                                                    .when(bill.status == "overdue", |d| {
                                                        d.text_color(cx.theme().danger)
                                                    })
                                                    .child(bill.status.clone()),
                                            )
                                            .child(format::money(bill.amount, &cur))
                                    }))
                                    .when(count > 10, |c| {
                                        c.child(widgets::muted(format!("+{}", count - 10), cx))
                                    }),
                            )
                        })
                        .into_any_element(),
                )
            }
            _ => None,
        };
        widgets::card(cx)
            .flex_1()
            .min_w(px(360.))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .truncate()
                            .text_start(cx)
                            .child(s.name.clone()),
                    )
                    .child(Self::active_tag(s.is_active)),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .child(detail(
                        IconName::Mail,
                        t("erp.suppliers.email"),
                        s.email.clone(),
                    ))
                    .child(detail(
                        IconName::Phone,
                        t("erp.suppliers.phone"),
                        s.phone.clone(),
                    )),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_3()
                    .child(detail(
                        IconName::MapPin,
                        t("desktopErp.suppliers.location"),
                        location(s),
                    ))
                    .child(detail(
                        IconName::ReceiptText,
                        t("desktopErp.suppliers.terms"),
                        s.payment_terms.clone(),
                    )),
            )
            .children(bills)
            .into_any_element()
    }

    fn render_cards(
        &self,
        suppliers: &[Supplier],
        has_more: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if suppliers.is_empty() && self.page == 1 {
            return widgets::empty_state(
                IconName::Users,
                t("erp.suppliers.title"),
                Some(t("erpCommon.noData").into()),
                None,
                cx,
            )
            .into_any_element();
        }
        let can_edit = can(cx, "erp:suppliers:edit");
        let can_delete = can(cx, "erp:suppliers:delete");
        let scorecards = self.scorecards.then(|| {
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_3()
                .children(suppliers.iter().map(|s| self.render_scorecard(s, cx)))
        });
        let cards = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_4()
            .children(suppliers.iter().map(|s| {
                let id = s.id.get();
                let (edit_s, del_s) = (s.clone(), s.clone());
                let place = if s.address.is_empty() {
                    location(s)
                } else {
                    s.address.clone()
                };
                widgets::card(cx)
                    .w(px(320.))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_start()
                            .child(
                                div()
                                    .size_10()
                                    .flex_none()
                                    .rounded_lg()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(cx.theme().accent)
                                    .text_sm()
                                    .font_bold()
                                    .child(initials(&s.name)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .truncate()
                                            .text_start(cx)
                                            .child(s.name.clone()),
                                    )
                                    .child(widgets::muted(location(s), cx).truncate()),
                            )
                            .child(Self::active_tag(s.is_active)),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .gap_2()
                                    .items_center()
                                    .child(Icon::new(IconName::Mail).size_3())
                                    .child(div().truncate().child(s.email.clone())),
                            )
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .gap_2()
                                    .items_center()
                                    .child(Icon::new(IconName::Phone).size_3())
                                    .child(s.phone.clone()),
                            ),
                    )
                    .child(div().h(px(1.)).bg(cx.theme().border))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .justify_between()
                            .gap_2()
                            .items_center()
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .gap_1()
                                    .min_w_0()
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::MapPin)
                                            .size_3()
                                            .text_color(cx.theme().primary),
                                    )
                                    .child(div().text_xs().truncate().child(if place.is_empty() {
                                        t("desktopErp.suppliers.noAddress")
                                    } else {
                                        place
                                    })),
                            )
                            .child(widgets::status_tag(
                                if s.payment_terms.is_empty() {
                                    t("desktopErp.suppliers.noTerms")
                                } else {
                                    s.payment_terms.clone()
                                },
                                Tone::Neutral,
                            )),
                    )
                    .when(can_edit || can_delete, |c| {
                        c.child(
                            h_flex()
                                .flex_row_dir(cx)
                                .gap_1()
                                .justify_end()
                                .when(can_edit, |r| {
                                    r.child(
                                        Button::new(SharedString::from(format!("sup-edit-{id}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Pencil)
                                            .label(t("common.edit"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_form(Some(edit_s.clone()), window, cx)
                                            })),
                                    )
                                })
                                .when(can_delete, |r| {
                                    r.child(
                                        Button::new(SharedString::from(format!("sup-del-{id}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Trash)
                                            .label(t("common.delete"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.confirm_delete(&del_s, window, cx)
                                            })),
                                    )
                                }),
                        )
                    })
            }));
        let view = cx.entity().downgrade();
        let pager = common::pager(
            self.page,
            has_more,
            suppliers.len(),
            PAGE_SIZE as usize,
            None,
            move |page, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.page = page;
                    this.load(cx);
                });
            },
            cx,
        );
        v_flex()
            .gap_4()
            .children(scorecards)
            .child(cards)
            .child(pager)
            .into_any_element()
    }
}

impl Render for SuppliersPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle: SharedString = match &self.all {
            Loadable::Ready(all) => {
                let n = all.iter().filter(|s| s.is_active).count() as i64;
                t_count("erp.suppliers.activeCount", n, &[("count", &n.to_string())]).into()
            }
            Loadable::Failed(_) => t("erpErrors.generic").into(),
            _ => "…".into(),
        };
        let mut actions = vec![
            Button::new("sup-scorecards")
                .small()
                .icon(IconName::ChartColumn)
                .label(t("erp.suppliers.scorecards"))
                .when(self.scorecards, |b| b.primary())
                .when(!self.scorecards, |b| b.outline())
                .on_click(cx.listener(|this, _, _, cx| this.toggle_scorecards(cx)))
                .into_any_element(),
            common::outline_button("sup-export", t("desktopErp.suppliers.export"))
                .icon(IconName::Download)
                .disabled(self.all.ready().is_none())
                .on_click(cx.listener(|this, _, window, cx| this.export(window, cx)))
                .into_any_element(),
        ];
        if can(cx, "erp:suppliers:create") {
            actions.push(
                common::primary_button("sup-new", t("erp.suppliers.add"), IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(None, window, cx)))
                    .into_any_element(),
            );
        }
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let ready = self
            .suppliers
            .ready()
            .cloned()
            .map(|(s, more)| self.render_cards(&s, more, cx));
        let body = common::show(
            &self.suppliers,
            ready,
            cx.listener(|this, _, _, cx| this.reload(cx)),
            cx,
        );
        widgets::page(
            "erp-suppliers",
            widgets::page_header(t("erpNav.suppliers"), Some(subtitle), actions, cx),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{initials, validate, SupplierDraft};

    #[test]
    fn supplier_needs_name_email_city_and_country() {
        let full = SupplierDraft {
            name: " Acme ".into(),
            email: "a@acme.test".into(),
            city: "Lyon".into(),
            country: "FR".into(),
            ..Default::default()
        };
        let ok = validate(&full).unwrap();
        assert_eq!(ok.name, "Acme");
        for blank in 0..4 {
            let mut d = full.clone();
            match blank {
                0 => d.name = "  ".into(),
                1 => d.email.clear(),
                2 => d.city.clear(),
                _ => d.country.clear(),
            }
            assert_eq!(validate(&d).unwrap_err(), "erp.suppliers.requiredFields");
        }
    }

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials("north star trading"), "NS");
    }
}

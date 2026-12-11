//! `/erp/price-lists`: price list cards with create (web `PriceLists.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::price_list::v1::{
    CreatePriceListRequest, ListPriceListsQuery, PriceList, PriceListServiceClient,
};
use gpui_kit::component::{
    button::Button,
    checkbox::Checkbox,
    input::{Input, InputState},
    Icon,
};
use rtylr_ui::prelude::*;

const MANAGE: &str = "erp:price_lists:manage";

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| PriceListsPage::new(window, cx)).into()
}

struct PriceListForm {
    name: Entity<InputState>,
    currency: Entity<InputState>,
    is_default: bool,
    error: Option<String>,
}

pub struct PriceListsPage {
    lists: Loadable<Vec<PriceList>>,
    form: Option<PriceListForm>,
    saving: bool,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl PriceListsPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            lists: Loadable::Loading,
            form: None,
            saving: false,
            _load: None,
            _save: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.lists = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                PriceListServiceClient(c)
                    .list_price_lists(&ListPriceListsQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(0),
                    })
                    .map(|r| r.price_lists)
            },
            |this, r, _| this.lists = r.into(),
        ));
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Some(PriceListForm {
            name: common::input(window, cx, t("erpCommon.name"), ""),
            currency: common::input(window, cx, t("erp.priceLists.currencyPlaceholder"), "USD"),
            is_default: false,
            error: None,
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let name = common::value(&form.name, cx);
        if name.is_empty() {
            form.error = Some(t("erp.priceLists.nameRequired"));
            cx.notify();
            return;
        }
        let body = CreatePriceListRequest {
            name,
            currency: common::value(&form.currency, cx),
            is_default: form.is_default,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| PriceListServiceClient(c).create_price_list(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.priceLists.created"), cx);
                        this.form = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn render_form(&self, form: &PriceListForm, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .max_w(px(520.))
            .child(widgets::section_title(t("erp.priceLists.newPriceList"), cx))
            .child(widgets::field(
                t("erpCommon.name"),
                Input::new(&form.name),
                form.error.clone().map(Into::into),
                cx,
            ))
            .child(widgets::field(
                t("erp.priceLists.currencyPlaceholder"),
                Input::new(&form.currency),
                None,
                cx,
            ))
            .child(
                Checkbox::new("pl-default")
                    .label(t("erp.priceLists.setDefault"))
                    .checked(form.is_default)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        if let Some(f) = this.form.as_mut() {
                            f.is_default = *checked;
                        }
                        cx.notify();
                    })),
            )
            .child(common::form_actions(
                self.saving,
                t("erpCommon.create"),
                cx.listener(|this, _, _, cx| {
                    this.form = None;
                    cx.notify();
                }),
                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                cx,
            ))
            .into_any_element()
    }

    fn render_cards(&self, lists: &[PriceList], cx: &mut Context<Self>) -> AnyElement {
        if lists.is_empty() {
            let action = if can(cx, MANAGE) {
                Button::new("empty-new")
                    .outline()
                    .small()
                    .label(t("erp.priceLists.newPriceList"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
            } else {
                Button::new("empty-refresh")
                    .outline()
                    .small()
                    .label(t("erp.priceLists.refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.load(cx)))
            };
            return widgets::empty_state(
                IconName::Tags,
                t("erp.priceLists.empty.title"),
                Some(t("erp.priceLists.empty.description").into()),
                Some(action.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_4()
            .children(lists.iter().map(|l| {
                widgets::card(cx).w(px(420.)).child(
                    h_flex()
                        .flex_row_dir(cx)
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size_10()
                                .flex_none()
                                .rounded_lg()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(cx.theme().accent)
                                .child(Icon::new(IconName::Tags)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .items_start()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .truncate()
                                        .child(l.name.clone()),
                                )
                                .when(!l.currency.is_empty(), |c| {
                                    c.child(widgets::status_tag(l.currency.clone(), Tone::Info))
                                }),
                        )
                        .when(l.is_default, |r| {
                            r.child(widgets::status_tag(
                                t("erp.warehouses.status.default"),
                                Tone::Success,
                            ))
                        }),
                )
            }))
            .into_any_element()
    }
}

impl Render for PriceListsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = vec![];
        if can(cx, MANAGE) {
            actions.push(
                common::primary_button(
                    "new-price-list",
                    t("erp.priceLists.newPriceList"),
                    IconName::Plus,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                .into_any_element(),
            );
        }
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let ready = self
            .lists
            .ready()
            .cloned()
            .map(|l| self.render_cards(&l, cx));
        let body = common::show(
            &self.lists,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-price-lists",
            widgets::page_header(
                t("erpNav.priceLists"),
                Some(t("erp.priceLists.subtitle").into()),
                actions,
                cx,
            ),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

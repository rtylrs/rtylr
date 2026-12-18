//! `/erp/warehouses`: warehouse cards with create and delete (web
//! `Warehouses.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::warehouse::v1::{
    CreateWarehouseRequest, ListWarehousesQuery, Warehouse, WarehouseServiceClient,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    Icon,
};
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| WarehousesPage::new(window, cx)).into()
}

struct WarehouseForm {
    name: Entity<InputState>,
    address: Entity<InputState>,
    manager: Entity<InputState>,
    capacity: Entity<InputState>,
    name_error: Option<String>,
    capacity_error: Option<String>,
}

pub struct WarehousesPage {
    warehouses: Loadable<Vec<Warehouse>>,
    form: Option<WarehouseForm>,
    saving: bool,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

/// Capacity as the web accepts it: blank is 0, otherwise a whole number ≥ 0.
fn parse_capacity(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Some(0);
    }
    raw.parse::<i64>().ok().filter(|v| *v >= 0)
}

/// "Address — City, Country", skipping blanks.
fn location_line(w: &Warehouse) -> String {
    let place: Vec<&str> = [w.city.as_str(), w.country.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    let place = place.join(", ");
    [w.address.as_str(), place.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" — ")
}

impl WarehousesPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            warehouses: Loadable::Loading,
            form: None,
            saving: false,
            _load: None,
            _save: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.warehouses = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                WarehouseServiceClient(c)
                    .list_warehouses(&ListWarehousesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(0),
                    })
                    .map(|r| r.warehouses)
            },
            |this, r, _| this.warehouses = r.into(),
        ));
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Some(WarehouseForm {
            name: common::input(window, cx, t("erp.warehouses.fields.name"), ""),
            address: common::input(window, cx, t("erp.warehouses.fields.address"), ""),
            manager: common::input(window, cx, t("erp.warehouses.fields.manager"), ""),
            capacity: common::input(window, cx, t("erp.warehouses.fields.capacity"), ""),
            name_error: None,
            capacity_error: None,
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let name = common::value(&form.name, cx);
        let capacity = parse_capacity(&common::value(&form.capacity, cx));
        form.name_error = name
            .is_empty()
            .then(|| t("erp.warehouses.validation.nameRequired"));
        form.capacity_error = capacity
            .is_none()
            .then(|| t("desktopErp.warehouses.capacityInvalid"));
        let (Some(capacity), None) = (capacity, form.name_error.as_ref()) else {
            cx.notify();
            return;
        };
        let body = CreateWarehouseRequest {
            name,
            address: common::value(&form.address, cx),
            city: String::new(),
            country: String::new(),
            manager_name: common::value(&form.manager, cx),
            capacity: capacity.into(),
            is_default: false,
            is_active: true,
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| WarehouseServiceClient(c).create_warehouse(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.warehouses.toast.created"), cx);
                        this.form = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn confirm_delete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("erp.warehouses.deleteConfirm.title"),
            t("erp.warehouses.deleteConfirm.description"),
            true,
            move |window, cx| {
                let _ = view.update(cx, |this, cx| this.delete(id, window, cx));
            },
        );
    }

    fn delete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| WarehouseServiceClient(c).delete_warehouse(id),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.warehouses.toast.deleted"), cx);
                    this.load(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn render_form(&self, form: &WarehouseForm, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .max_w(px(560.))
            .child(widgets::section_title(t("erp.warehouses.new"), cx))
            .child(widgets::field(
                t("erp.warehouses.fields.name"),
                Input::new(&form.name),
                form.name_error.clone().map(Into::into),
                cx,
            ))
            .child(widgets::field(
                t("erp.warehouses.fields.address"),
                Input::new(&form.address),
                None,
                cx,
            ))
            .child(widgets::field(
                t("erp.warehouses.fields.manager"),
                Input::new(&form.manager),
                None,
                cx,
            ))
            .child(widgets::field(
                t("erp.warehouses.fields.capacity"),
                Input::new(&form.capacity),
                form.capacity_error.clone().map(Into::into),
                cx,
            ))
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

    fn render_card(&self, w: &Warehouse, cx: &mut Context<Self>) -> Div {
        let id = w.id.get();
        let muted = cx.theme().muted_foreground;
        let location = location_line(w);
        widgets::card(cx)
            .w(px(420.))
            .child(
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
                            .child(Icon::new(IconName::Warehouse)),
                    )
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .truncate()
                                    .child(w.name.clone()),
                            )
                            .when(w.is_default, |r| {
                                r.child(widgets::status_tag(
                                    t("erp.warehouses.status.default"),
                                    Tone::Success,
                                ))
                            })
                            .when(!w.is_active, |r| {
                                r.child(widgets::status_tag(
                                    t("erp.warehouses.status.inactive"),
                                    Tone::Danger,
                                ))
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("del-{id}")))
                            .ghost()
                            .small()
                            .icon(IconName::Trash)
                            .accessibility_label(t("erp.warehouses.delete"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_delete(id, window, cx)
                            })),
                    ),
            )
            .when(!location.is_empty(), |c| {
                c.child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .text_xs()
                        .text_color(muted)
                        .child(Icon::new(IconName::MapPin).xsmall())
                        .child(location),
                )
            })
            .when(!w.manager_name.is_empty(), |c| {
                c.child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .text_xs()
                        .text_color(muted)
                        .child(Icon::new(IconName::User).xsmall())
                        .child(t_args(
                            "erp.warehouses.managedBy",
                            &[("name", &w.manager_name)],
                        )),
                )
            })
            .when(w.capacity.get() > 0, |c| {
                c.child(widgets::key_value(
                    t("erp.warehouses.capacity"),
                    format::number(w.capacity.get() as f64, 0),
                    cx,
                ))
            })
    }

    fn render_cards(&self, list: &[Warehouse], cx: &mut Context<Self>) -> AnyElement {
        if list.is_empty() {
            return widgets::empty_state(
                IconName::Warehouse,
                t("erp.warehouses.empty.title"),
                Some(t("erp.warehouses.empty.description").into()),
                Some(
                    Button::new("empty-new")
                        .outline()
                        .small()
                        .label(t("erp.warehouses.new"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        let cards: Vec<Div> = list.iter().map(|w| self.render_card(w, cx)).collect();
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_4()
            .children(cards)
            .into_any_element()
    }
}

impl Render for WarehousesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let subtitle = self.warehouses.ready().map(|w| {
            SharedString::from(t_count(
                "erp.warehouses.count",
                w.len() as i64,
                &[("count", &w.len().to_string())],
            ))
        });
        let actions =
            vec![
                common::primary_button("new-warehouse", t("erp.warehouses.new"), IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                    .into_any_element(),
            ];
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let ready = self
            .warehouses
            .ready()
            .cloned()
            .map(|w| self.render_cards(&w, cx));
        let body = common::show(
            &self.warehouses,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-warehouses",
            widgets::page_header(t("erp.warehouses.title"), subtitle, actions, cx),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{location_line, parse_capacity};
    use rtylr_api::contracts::erp::warehouse::v1::Warehouse;

    #[test]
    fn capacity_is_a_non_negative_whole_number_or_blank() {
        assert_eq!(parse_capacity(""), Some(0));
        assert_eq!(parse_capacity(" 250 "), Some(250));
        assert_eq!(parse_capacity("-1"), None);
        assert_eq!(parse_capacity("2.5"), None);
        assert_eq!(parse_capacity("x"), None);
    }

    #[test]
    fn location_skips_missing_parts() {
        let mut w = Warehouse {
            address: "1 Main St".into(),
            city: "Lyon".into(),
            ..Default::default()
        };
        assert_eq!(location_line(&w), "1 Main St — Lyon");
        w.address.clear();
        w.country = "FR".into();
        assert_eq!(location_line(&w), "Lyon, FR");
    }
}

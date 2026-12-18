//! `/erp/brands`: brand cards with create and delete (web `Brands.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::brand::v1::{Brand, BrandServiceClient, CreateBrandRequest, ListBrandsQuery};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| BrandsPage::new(window, cx)).into()
}

struct BrandForm {
    name: Entity<InputState>,
    description: Entity<InputState>,
    error: Option<String>,
}

pub struct BrandsPage {
    brands: Loadable<Vec<Brand>>,
    form: Option<BrandForm>,
    saving: bool,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

/// Initials shown in the brand badge.
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

impl BrandsPage {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            brands: Loadable::Loading,
            form: None,
            saving: false,
            _load: None,
            _save: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.brands = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = BrandServiceClient(c).list_brands(&ListBrandsQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((r.brands, r.has_more))
                })
            },
            |this, r, _| this.brands = r.into(),
        ));
    }

    fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Some(BrandForm {
            name: common::input(window, cx, t("erp.brands.namePlaceholder"), ""),
            description: common::input(window, cx, t("erp.brands.descriptionPlaceholder"), ""),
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
            form.error = Some(t("erp.brands.nameRequired"));
            cx.notify();
            return;
        }
        let body = CreateBrandRequest {
            name,
            description: common::value(&form.description, cx),
            logo_url: String::new(),
        };
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| BrandServiceClient(c).create_brand(&body),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(_) => {
                        notify::success(window, t("erp.brands.created"), cx);
                        this.form = None;
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
    }

    fn confirm_delete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("erp.brands.confirmDeleteTitle"),
            t("erp.brands.confirmDeleteBody"),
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
            move |c| BrandServiceClient(c).delete_brand(id),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.brands.deleted"), cx);
                    this.load(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn render_form(&self, form: &BrandForm, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .max_w(px(520.))
            .child(widgets::section_title(t("erp.brands.newBrand"), cx))
            .child(widgets::field(
                t("erp.brands.namePlaceholder"),
                Input::new(&form.name),
                form.error.clone().map(Into::into),
                cx,
            ))
            .child(widgets::field(
                t("erp.brands.descriptionPlaceholder"),
                Input::new(&form.description),
                None,
                cx,
            ))
            .child(common::form_actions(
                self.saving,
                t("erp.common.create"),
                cx.listener(|this, _, _, cx| {
                    this.form = None;
                    cx.notify();
                }),
                cx.listener(|this, _, window, cx| this.submit(window, cx)),
                cx,
            ))
            .into_any_element()
    }

    fn render_cards(&self, brands: &[Brand], cx: &mut Context<Self>) -> AnyElement {
        if brands.is_empty() {
            return widgets::empty_state(
                IconName::Tag,
                t("erp.brands.empty.title"),
                Some(t("erp.brands.empty.description").into()),
                can(cx, "erp:products:create").then(|| {
                    Button::new("empty-new")
                        .outline()
                        .small()
                        .label(t("erp.brands.newBrand"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                        .into_any_element()
                }),
                cx,
            )
            .into_any_element();
        }
        let can_delete = can(cx, "erp:products:delete");
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_4()
            .children(brands.iter().map(|b| {
                let id = b.id.get();
                widgets::card(cx)
                    .w(px(300.))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .gap_3()
                            .items_center()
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
                                    .child(initials(&b.name)),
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
                                            .child(b.name.clone()),
                                    )
                                    .child(widgets::muted(
                                        t_count(
                                            "desktopErp.brands.productCount",
                                            b.product_count.get(),
                                            &[("count", &b.product_count.get().to_string())],
                                        ),
                                        cx,
                                    )),
                            )
                            .when(can_delete, |row| {
                                row.child(
                                    Button::new(SharedString::from(format!("del-{id}")))
                                        .ghost()
                                        .small()
                                        .icon(IconName::Trash)
                                        .accessibility_label(t("erp.brands.deleteAria"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.confirm_delete(id, window, cx)
                                        })),
                                )
                            }),
                    )
                    .when(!b.description.is_empty(), |c| {
                        c.child(widgets::muted(b.description.clone(), cx))
                    })
            }))
            .into_any_element()
    }
}

impl Render for BrandsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.brands.ready().map(|b| b.len()).unwrap_or(0) as i64;
        let subtitle = self.brands.ready().map(|_| {
            SharedString::from(t_count(
                "erp.brands.countAcrossCatalog",
                count,
                &[("count", &count.to_string())],
            ))
        });
        let mut actions = vec![];
        if can(cx, "erp:products:create") {
            actions.push(
                common::primary_button("new-brand", t("erp.brands.newBrand"), IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)))
                    .into_any_element(),
            );
        }
        let form = self.form.as_ref().map(|f| self.render_form(f, cx));
        let ready = self
            .brands
            .ready()
            .cloned()
            .map(|b| self.render_cards(&b, cx));
        let body = common::show(
            &self.brands,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-brands",
            widgets::page_header(t("erpNav.brands"), subtitle, actions, cx),
            v_flex().gap_4().children(form).child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn badge_uses_the_first_two_word_initials() {
        assert_eq!(initials("acme corp ltd"), "AC");
        assert_eq!(initials(""), "");
    }
}

//! `/erp/categories`: quick-add bar, inline rename and delete (web
//! `Categories.tsx`).

use crate::common::{self, LIST_LIMIT};
use contracts::erp::category::v1::{
    Category, CategoryServiceClient, CreateCategoryRequest, ListCategoriesQuery, UpdateCategoryBody,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    Icon,
};
use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| CategoriesPage::new(window, cx)).into()
}

struct Editing {
    id: i64,
    description: String,
    name: Entity<InputState>,
    _enter: Subscription,
}

pub struct CategoriesPage {
    categories: Loadable<Vec<Category>>,
    new_name: Entity<InputState>,
    editing: Option<Editing>,
    creating: bool,
    _enter: Subscription,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

/// The trimmed name, or the reason it can't be saved.
fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        Err(t("erp.categories.nameRequired"))
    } else {
        Ok(name.to_string())
    }
}

impl CategoriesPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let new_name = common::input(window, cx, t("erp.categories.newNamePlaceholder"), "");
        let enter = cx.subscribe_in(&new_name, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.create(window, cx);
            }
        });
        let mut page = Self {
            categories: Loadable::Loading,
            new_name,
            editing: None,
            creating: false,
            _enter: enter,
            _load: None,
            _save: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.categories = Loadable::Loading;
        self._load = Some(spawn_api(
            cx,
            |c| {
                common::fetch_all(c, |c, offset| {
                    let r = CategoryServiceClient(c).list_categories(&ListCategoriesQuery {
                        limit: Some(LIST_LIMIT),
                        offset: Some(offset),
                    })?;
                    Ok((r.categories, r.has_more))
                })
            },
            |this, r, _| this.categories = r.into(),
        ));
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating {
            return;
        }
        let name = match validate_name(&self.new_name.read(cx).value()) {
            Ok(n) => n,
            Err(msg) => return notify::error(window, msg, cx),
        };
        self.creating = true;
        let body = CreateCategoryRequest {
            name: name.clone(),
            description: String::new(),
        };
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| CategoryServiceClient(c).create_category(&body),
            move |this, r, window, cx| {
                this.creating = false;
                match r {
                    Ok(_) => {
                        notify::success(
                            window,
                            t_args("erp.categories.created", &[("name", &name)]),
                            cx,
                        );
                        common::set_value(&this.new_name, "", window, cx);
                        this.load(cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn start_edit(&mut self, cat: &Category, window: &mut Window, cx: &mut Context<Self>) {
        let name = common::input(window, cx, t("erpCommon.name"), cat.name.clone());
        let enter = cx.subscribe_in(&name, window, |this, _, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.save_edit(window, cx);
            }
        });
        name.update(cx, |i, cx| i.focus(window, cx));
        self.editing = Some(Editing {
            id: cat.id.get(),
            description: cat.description.clone(),
            name,
            _enter: enter,
        });
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.as_ref() else {
            return;
        };
        let name = match validate_name(&edit.name.read(cx).value()) {
            Ok(n) => n,
            Err(msg) => return notify::error(window, msg, cx),
        };
        let id = edit.id;
        let body = UpdateCategoryBody {
            name,
            description: edit.description.clone(),
        };
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| CategoryServiceClient(c).update_category(id, &body),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.categories.updated"), cx);
                    this.editing = None;
                    this.load(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn confirm_delete(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        notify::confirm(
            window,
            cx,
            t("erp.categories.confirmDeleteTitle"),
            t("erp.categories.confirmDeleteBody"),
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
            move |c| CategoryServiceClient(c).delete_category(id),
            |this, r, window, cx| match r {
                Ok(_) => {
                    notify::success(window, t("erp.categories.deleted"), cx);
                    this.load(cx);
                }
                Err(e) => notify::api_error(window, &e, cx),
            },
        ));
    }

    fn render_row(&self, cat: &Category, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = cat.id.get();
        let editing = self.editing.as_ref().filter(|e| e.id == id);
        let main = match editing {
            Some(e) => div()
                .flex_1()
                .child(Input::new(&e.name).small())
                .into_any_element(),
            None => v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_start(cx)
                        .child(cat.name.clone()),
                )
                .when(!cat.description.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .text_start(cx)
                            .child(cat.description.clone()),
                    )
                })
                .into_any_element(),
        };
        let buttons: Vec<AnyElement> = if editing.is_some() {
            vec![
                Button::new(SharedString::from(format!("save-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Check)
                    .accessibility_label(t("erp.categories.saveAria"))
                    .on_click(cx.listener(|this, _, window, cx| this.save_edit(window, cx)))
                    .into_any_element(),
                Button::new(SharedString::from(format!("cancel-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .accessibility_label(t("erp.categories.cancelEditAria"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editing = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            ]
        } else {
            let c = cat.clone();
            vec![
                Button::new(SharedString::from(format!("edit-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Pencil)
                    .accessibility_label(t("erp.categories.editAria"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.start_edit(&c, window, cx)),
                    )
                    .into_any_element(),
                Button::new(SharedString::from(format!("del-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Trash)
                    .accessibility_label(t("erpCommon.delete"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.confirm_delete(id, window, cx)),
                    )
                    .into_any_element(),
            ]
        };
        h_flex()
            .flex_row_dir(cx)
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .when(!last, |r| r.border_b_1().border_color(cx.theme().border))
            .child(
                div()
                    .size_8()
                    .flex_none()
                    .rounded_lg()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().accent)
                    .child(Icon::new(IconName::Folder).small()),
            )
            .child(main)
            .children(buttons)
            .into_any_element()
    }

    fn render_list(&self, cats: &[Category], cx: &mut Context<Self>) -> AnyElement {
        if cats.is_empty() {
            let input = self.new_name.clone();
            return widgets::empty_state(
                IconName::Folder,
                t("erp.categories.empty.title"),
                Some(t("erp.categories.empty.description").into()),
                Some(
                    Button::new("empty-add")
                        .outline()
                        .small()
                        .label(t("erp.categories.addCategory"))
                        .on_click(move |_, window, cx| {
                            input.update(cx, |i, cx| i.focus(window, cx))
                        })
                        .into_any_element(),
                ),
                cx,
            )
            .into_any_element();
        }
        let n = cats.len();
        let rows: Vec<AnyElement> = cats
            .iter()
            .enumerate()
            .map(|(i, c)| self.render_row(c, i + 1 == n, cx))
            .collect();
        v_flex().children(rows).into_any_element()
    }
}

impl Render for CategoriesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let add_bar = widgets::card(cx).child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .items_center()
                .child(div().flex_1().child(Input::new(&self.new_name)))
                .child(
                    common::primary_button(
                        "add-category",
                        t("erp.categories.addCategory"),
                        IconName::Plus,
                    )
                    .loading(self.creating)
                    .disabled(self.creating)
                    .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                ),
        );
        let ready = self
            .categories
            .ready()
            .cloned()
            .map(|c| self.render_list(&c, cx));
        let body = common::show(
            &self.categories,
            ready,
            cx.listener(|this, _, _, cx| this.load(cx)),
            cx,
        );
        widgets::page(
            "erp-categories",
            widgets::page_header(
                t("erpNav.categories"),
                Some(t("erp.categories.subtitle").into()),
                vec![],
                cx,
            ),
            v_flex().gap_4().child(add_bar).child(
                widgets::card(cx)
                    .p_0()
                    .gap_0()
                    .overflow_hidden()
                    .child(body),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::validate_name;

    #[test]
    fn names_are_trimmed_and_required() {
        assert_eq!(validate_name("  Drinks "), Ok("Drinks".to_string()));
        assert!(validate_name("   ").is_err());
    }
}

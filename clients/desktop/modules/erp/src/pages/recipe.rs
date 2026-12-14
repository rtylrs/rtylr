//! The Recipe card of `/erp/products/:id` (web `RecipeCard.tsx`): what one
//! unit of the product is made of. Selling or wasting the product takes these
//! ingredients out of stock instead of the product itself. The card shows only
//! while the business has `app.pos.register` on, as on the web.

use crate::common::{self, Choice, ChoiceSelect};
use contracts::erp::product::v1::{ListProductsQuery, Product, ProductServiceClient};
use contracts::erp::recipe::v1::{Recipe, RecipeServiceClient, SaveRecipeBody, SaveRecipeLine};
use contracts::hub::feature::v1::{
    FeatureResolution, FeatureServiceClient, ResolveMyFeaturesRequest,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    select::{Select, SelectEvent, SelectState},
    Icon,
};
use rtylr_ui::prelude::*;
use std::collections::BTreeMap;
use std::time::Duration;

/// The flag that ships recipes dark, read the way the web's `useFeatureFlag`
/// reads it.
pub(crate) const FLAG: &str = "app.pos.register";

/// The largest quantity the stock columns hold: decimal(14,3), as the
/// server's `recipe.MaxQuantity` and the web's `parseRecipeQuantity`.
const MAX_QUANTITY: f64 = 99_999_999_999.999;

/// One page of ingredient search results, as the web card's `useProducts`.
const SEARCH_PAGE_SIZE: i64 = 20;

const SAVE_FAILED: &str = "erp.products.recipe.errors.saveFailed";

// The server's reasons for refusing a recipe, matched to the strings shown
// for them, exactly as the web's `recipeSaveErrorKey`.
const REFUSALS: [(&str, &str); 5] = [
    (
        "an ingredient has its own recipe",
        "erp.products.recipe.errors.ingredientHasRecipe",
    ),
    (
        "the product is an ingredient of another recipe",
        "erp.products.recipe.errors.usedAsIngredient",
    ),
    (
        "ingredient not found",
        "erp.products.recipe.errors.ingredientNotFound",
    ),
    (
        "ingredient quantity must be above zero",
        "erp.products.recipe.errors.invalidQuantity",
    ),
    (
        "recipe has too many lines",
        "erp.products.recipe.errors.tooManyLines",
    ),
];

/// True when the business has the flag on. Anything missing is off, so the
/// card stays hidden when the flags cannot be read.
pub(crate) fn flag_on(features: &BTreeMap<String, FeatureResolution>) -> bool {
    features.get(FLAG).is_some_and(|f| f.enabled)
}

/// A quantity typed by the user: above zero and within the stock columns, with
/// at most the three decimals the stock ledger keeps. Latin or Arabic-Indic digits, and a point, comma or
/// Arabic decimal mark, as the web's `parseRecipeQuantity`.
pub(crate) fn parse_quantity(text: &str) -> Option<f64> {
    let mut latin = String::new();
    let mut marked = false;
    for c in text.trim().chars() {
        let digit = match c {
            '0'..='9' => Some(c as u32 - '0' as u32),
            '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
            '\u{06F0}'..='\u{06F9}' => Some(c as u32 - 0x06F0),
            _ => None,
        };
        match digit {
            Some(d) => latin.push(char::from_digit(d, 10)?),
            None if !marked && matches!(c, '.' | ',' | '\u{066B}') => {
                marked = true;
                latin.push('.');
            }
            None => return None,
        }
    }
    let (whole, fraction) = latin.split_once('.').unwrap_or((latin.as_str(), "0"));
    if whole.is_empty() || fraction.is_empty() || fraction.len() > 3 {
        return None;
    }
    let value: f64 = latin.parse().ok()?;
    (value.is_finite() && value > 0.0 && value <= MAX_QUANTITY).then_some(value)
}

/// The locale key explaining why a save failed.
pub(crate) fn save_error_key(error: &ApiError) -> &'static str {
    match error.status() {
        Some(409) => "erp.products.recipe.errors.conflict",
        Some(400) => {
            let message = error.server_message().unwrap_or_default().to_lowercase();
            REFUSALS
                .iter()
                .find(|(reason, _)| message.contains(reason))
                .map_or(SAVE_FAILED, |(_, key)| key)
        }
        _ => SAVE_FAILED,
    }
}

/// The body to save, or `None` while any quantity is not a valid one.
pub(crate) fn save_body(base_version: i64, lines: &[(i64, &str)]) -> Option<SaveRecipeBody> {
    let lines = lines
        .iter()
        .map(|(id, quantity)| {
            parse_quantity(quantity).map(|quantity| SaveRecipeLine {
                ingredient_product_id: (*id).into(),
                quantity,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SaveRecipeBody {
        base_version,
        lines,
    })
}

/// The server-side search for ingredients: one page of products whose name or
/// code matches what was typed, never the whole catalog.
pub(crate) fn search_query(text: &str) -> ListProductsQuery {
    let text = text.trim();
    ListProductsQuery {
        search: (!text.is_empty()).then(|| text.to_string()),
        category_id: None,
        limit: Some(SEARCH_PAGE_SIZE),
        offset: Some(0),
    }
}

/// Products that can be added: not this product and not one already listed.
pub(crate) fn ingredient_choices(
    products: &[Product],
    product_id: i64,
    taken: &[i64],
) -> Vec<Choice> {
    products
        .iter()
        .filter(|p| p.id.get() != product_id && !taken.contains(&p.id.get()))
        .map(|p| {
            let title = if p.unit.trim().is_empty() {
                p.name.clone()
            } else {
                format!("{} ({})", p.name, p.unit.trim())
            };
            Choice::new(p.id.get().to_string(), title)
        })
        .collect()
}

struct Line {
    ingredient_id: i64,
    name: String,
    unit: String,
    tracks: bool,
    quantity: Entity<InputState>,
}

pub struct RecipeCard {
    product_id: i64,
    unit: String,
    enabled: bool,
    can_edit: bool,
    recipe: Loadable<Recipe>,
    lines: Vec<Line>,
    products: Loadable<Vec<Product>>,
    search: Entity<InputState>,
    picker: ChoiceSelect,
    add_quantity: Entity<InputState>,
    saving: bool,
    subs: Vec<Subscription>,
    line_subs: Vec<Subscription>,
    _flag: Option<Task<()>>,
    _load: Option<Task<()>>,
    _products: Option<Task<()>>,
    _search: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl RecipeCard {
    pub fn new(product_id: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let picker = cx.new(|cx| SelectState::new(Vec::<Choice>::new(), None, window, cx));
        let search = common::input(window, cx, t("erp.products.recipe.search"), "");
        let add_quantity = common::input(window, cx, t("erp.products.recipe.quantity"), "");
        let mut card = Self {
            product_id,
            unit: String::new(),
            enabled: false,
            can_edit: can(cx, "erp:products:edit"),
            recipe: Loadable::Idle,
            lines: vec![],
            products: Loadable::Idle,
            search: search.clone(),
            picker: picker.clone(),
            add_quantity: add_quantity.clone(),
            saving: false,
            subs: vec![],
            line_subs: vec![],
            _flag: None,
            _load: None,
            _products: None,
            _search: None,
            _save: None,
        };
        card.subs.push(
            cx.subscribe(&picker, |_, _, _: &SelectEvent<Vec<Choice>>, cx| {
                cx.notify()
            }),
        );
        card.subs.push(Self::watch(&add_quantity, cx));
        // Searches 300 ms after the last keystroke, as the web's useDebounce.
        card.subs.push(
            cx.subscribe_in(&search, window, |this, _, e: &InputEvent, window, cx| {
                if !matches!(e, InputEvent::Change) {
                    return;
                }
                this._search = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(300))
                        .await;
                    let _ = this.update_in(cx, |card, window, cx| card.load_products(window, cx));
                }));
            }),
        );
        card._flag = Some(spawn_api_in(
            window,
            cx,
            |c| FeatureServiceClient(c).resolve_my_features(&ResolveMyFeaturesRequest::default()),
            |this, r, window, cx| {
                this.enabled = match r {
                    Ok(resolved) => flag_on(&resolved.features),
                    Err(e) => {
                        log::warn!("resolve features: {e:?}");
                        false
                    }
                };
                if this.enabled {
                    this.load(window, cx);
                    if this.can_edit {
                        this.load_products(window, cx);
                    }
                }
            },
        ));
        card
    }

    /// The product's unit, named in the hint ("for 1 kg of this product").
    pub fn set_unit(&mut self, unit: &str, cx: &mut Context<Self>) {
        self.unit = unit.trim().to_string();
        cx.notify();
    }

    fn watch(input: &Entity<InputState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(input, |_, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recipe = Loadable::Loading;
        let id = self.product_id;
        self._load = Some(spawn_api_in(
            window,
            cx,
            move |c| RecipeServiceClient(c).get_recipe(id),
            |this, r, window, cx| match r {
                Ok(resolved) => this.show(resolved.recipe, window, cx),
                Err(e) => this.recipe = Loadable::Failed(e),
            },
        ));
    }

    fn load_products(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.products = Loadable::Loading;
        let query = search_query(&common::value(&self.search, cx));
        self._products = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                ProductServiceClient(c)
                    .list_products(&query)
                    .map(|r| r.products)
            },
            |this, r, window, cx| {
                this.products = r.into();
                this.refresh_choices(window, cx);
            },
        ));
    }

    /// Shows a recipe as read from or saved to the server, dropping any edits.
    fn show(&mut self, recipe: Recipe, window: &mut Window, cx: &mut Context<Self>) {
        self.lines = recipe
            .lines
            .iter()
            .map(|l| Line {
                ingredient_id: l.ingredient_product_id.get(),
                name: l.ingredient_name.clone(),
                unit: l.ingredient_unit.clone(),
                tracks: l.ingredient_tracks_inventory,
                quantity: common::input(
                    window,
                    cx,
                    t("erp.products.recipe.quantity"),
                    common::num_text(l.quantity),
                ),
            })
            .collect();
        self.line_subs = self
            .lines
            .iter()
            .map(|l| Self::watch(&l.quantity, cx))
            .collect();
        self.recipe = Loadable::Ready(recipe);
        self.refresh_choices(window, cx);
    }

    fn taken(&self) -> Vec<i64> {
        self.lines.iter().map(|l| l.ingredient_id).collect()
    }

    fn refresh_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let products = self.products.ready().map(Vec::as_slice).unwrap_or_default();
        let choices = ingredient_choices(products, self.product_id, &self.taken());
        common::set_choices(&self.picker, choices, None, window, cx);
    }

    fn quantities(&self, cx: &App) -> Vec<(i64, String)> {
        self.lines
            .iter()
            .map(|l| (l.ingredient_id, common::value(&l.quantity, cx)))
            .collect()
    }

    /// True when the lines differ from the recipe last read or saved.
    fn dirty(&self, cx: &App) -> bool {
        let Some(recipe) = self.recipe.ready() else {
            return false;
        };
        let now = self.quantities(cx);
        now.len() != recipe.lines.len()
            || now.iter().zip(&recipe.lines).any(|((id, typed), saved)| {
                *id != saved.ingredient_product_id.get()
                    || parse_quantity(typed) != Some(saved.quantity)
            })
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = common::selected(&self.picker, cx).and_then(|v| v.parse::<i64>().ok())
        else {
            return;
        };
        let typed = common::value(&self.add_quantity, cx);
        if parse_quantity(&typed).is_none() {
            notify::error(window, t("erp.products.recipe.errors.invalidQuantity"), cx);
            return;
        }
        let Some(product) = self
            .products
            .ready()
            .and_then(|ps| ps.iter().find(|p| p.id.get() == id))
        else {
            return;
        };
        let line = Line {
            ingredient_id: id,
            name: product.name.clone(),
            unit: product.unit.clone(),
            tracks: product.track_inventory,
            quantity: common::input(window, cx, t("erp.products.recipe.quantity"), typed),
        };
        self.line_subs.push(Self::watch(&line.quantity, cx));
        self.lines.push(line);
        common::set_value(&self.add_quantity, "", window, cx);
        self.refresh_choices(window, cx);
        cx.notify();
    }

    fn remove(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix < self.lines.len() {
            self.lines.remove(ix);
            drop(self.line_subs.remove(ix));
            self.refresh_choices(window, cx);
            cx.notify();
        }
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(recipe) = self.recipe.ready().cloned() {
            self.show(recipe, window, cx);
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base_version) = self.recipe.ready().map(|r| r.version) else {
            return;
        };
        let quantities = self.quantities(cx);
        let typed: Vec<(i64, &str)> = quantities.iter().map(|(id, q)| (*id, q.as_str())).collect();
        let Some(body) = save_body(base_version, &typed) else {
            notify::error(window, t("erp.products.recipe.errors.invalidQuantity"), cx);
            return;
        };
        let id = self.product_id;
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| {
                let body =
                    serde_json::to_value(&body).map_err(|e| ApiError::Encode(e.to_string()))?;
                // The contract's PUT takes the body under "body", as on the web.
                let request = serde_json::json!({ "body": body });
                RecipeServiceClient(c).save_recipe(id, &request)
            },
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(saved) => {
                        let key = if saved.recipe.lines.is_empty() {
                            "erp.products.recipe.removed"
                        } else {
                            "erp.products.recipe.saved"
                        };
                        notify::success(window, t(key), cx);
                        this.show(saved.recipe, window, cx);
                    }
                    Err(e) => {
                        log::warn!("save recipe: {e:?}");
                        notify::error(window, t(save_error_key(&e)), cx);
                        if e.status() == Some(409) {
                            this.load(window, cx);
                        }
                    }
                }
            },
        ));
    }

    fn line_row(&self, ix: usize, line: &Line, cx: &mut Context<Self>) -> AnyElement {
        let name = if line.name.trim().is_empty() {
            t("erp.products.recipe.deletedIngredient")
        } else {
            line.name.clone()
        };
        let typed = common::value(&line.quantity, cx);
        let valid = parse_quantity(&typed).is_some();
        let mut label = v_flex().flex_1().min_w(px(0.)).child(
            div()
                .text_sm()
                .font_medium()
                .truncate()
                .text_start(cx)
                .child(name.clone()),
        );
        if !line.unit.trim().is_empty() {
            label = label.child(widgets::muted(line.unit.clone(), cx).text_xs());
        }
        if !line.tracks {
            label = label.child(widgets::muted(t("erp.products.recipe.notTracked"), cx).text_xs());
        }
        let mut row = h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .items_center()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(label);
        if self.can_edit {
            let mut quantity = div().w(px(120.)).child(
                Input::new(&line.quantity)
                    .small()
                    .aria_label(t_args("erp.products.recipe.quantityOf", &[("name", &name)])),
            );
            if !valid {
                quantity = quantity
                    .border_1()
                    .rounded_md()
                    .border_color(cx.theme().danger);
            }
            row = row.child(quantity).child(
                Button::new(("rm-recipe-line", ix))
                    .ghost()
                    .small()
                    .icon(IconName::Trash)
                    .accessibility_label(t_args("erp.products.recipe.remove", &[("name", &name)]))
                    .on_click(cx.listener(move |this, _, window, cx| this.remove(ix, window, cx))),
            );
        } else {
            row = row.child(div().text_sm().child(typed));
        }
        row.into_any_element()
    }

    fn add_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let placeholder = match &self.products {
            Loadable::Failed(_) => t("erp.products.recipe.productsUnavailable"),
            Loadable::Ready(_) => t("erp.products.recipe.chooseIngredient"),
            _ => t("erp.products.recipe.loadingProducts"),
        };
        let no_matches = t("erp.products.recipe.noMatches");
        let failed = matches!(self.products, Loadable::Failed(_));
        let ready = common::selected(&self.picker, cx).is_some()
            && parse_quantity(&common::value(&self.add_quantity, cx)).is_some();
        let search = h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .items_center()
            .child(
                div().flex_1().child(
                    Input::new(&self.search)
                        .small()
                        .aria_label(t("erp.products.recipe.search")),
                ),
            )
            .when(failed, |row| {
                row.child(
                    Button::new("retry-recipe-products")
                        .outline()
                        .small()
                        .label(t("erp.products.retry"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.load_products(window, cx)),
                        ),
                )
            });
        let pick = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                div().flex_1().min_w(px(200.)).child(
                    Select::new(&self.picker)
                        .placeholder(placeholder)
                        .empty(move |_, cx| {
                            div().p_2().child(widgets::muted(no_matches.clone(), cx))
                        })
                        .accessibility_label(t("erp.products.recipe.ingredient")),
                ),
            )
            .child(
                div().w(px(120.)).child(
                    Input::new(&self.add_quantity)
                        .small()
                        .aria_label(t("erp.products.recipe.quantity")),
                ),
            )
            .child(
                Button::new("add-recipe-line")
                    .outline()
                    .small()
                    .icon(IconName::Plus)
                    .label(t("erp.products.recipe.add"))
                    .disabled(!ready)
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            );
        v_flex()
            .gap_2()
            .child(search)
            .child(pick)
            .into_any_element()
    }
}

impl Render for RecipeCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.enabled {
            return div().into_any_element();
        }
        let unit = if self.unit.is_empty() {
            t("erp.products.recipe.oneUnit")
        } else {
            self.unit.clone()
        };
        let mut card = widgets::card(cx).child(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .items_center()
                        .child(Icon::new(IconName::ChefHat).size_4())
                        .child(widgets::section_title(t("erp.products.recipe.title"), cx)),
                )
                .child(widgets::muted(
                    t_args("erp.products.recipe.hint", &[("unit", &unit)]),
                    cx,
                )),
        );
        match &self.recipe {
            Loadable::Failed(_) => {
                return card
                    .child(widgets::inline_error(
                        t("erp.products.recipe.loadFailed"),
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            Button::new("retry-recipe")
                                .outline()
                                .small()
                                .label(t("erp.products.retry"))
                                .on_click(cx.listener(|this, _, window, cx| this.load(window, cx))),
                        ),
                    )
                    .into_any_element();
            }
            Loadable::Idle | Loadable::Loading => {
                return card.child(widgets::loading_state(cx)).into_any_element();
            }
            Loadable::Ready(_) => {}
        }
        if self.lines.is_empty() {
            card = card.child(widgets::muted(t("erp.products.recipe.empty"), cx));
        } else {
            let rows: Vec<AnyElement> = self
                .lines
                .iter()
                .enumerate()
                .map(|(ix, line)| self.line_row(ix, line, cx))
                .collect();
            card = card.child(v_flex().children(rows));
        }
        if !self.can_edit {
            return card.into_any_element();
        }
        let all_valid = self
            .lines
            .iter()
            .all(|l| parse_quantity(&common::value(&l.quantity, cx)).is_some());
        if !all_valid {
            card = card.child(widgets::inline_error(
                t("erp.products.recipe.errors.invalidQuantity"),
                cx,
            ));
        }
        let dirty = self.dirty(cx);
        card.child(self.add_row(cx))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("discard-recipe")
                            .ghost()
                            .small()
                            .label(t("erp.products.recipe.discard"))
                            .disabled(!dirty || self.saving)
                            .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx))),
                    )
                    .child(
                        Button::new("save-recipe")
                            .primary()
                            .small()
                            .icon(IconName::Check)
                            .label(if self.saving {
                                t("erp.products.recipe.saving")
                            } else {
                                t("erp.products.recipe.save")
                            })
                            .loading(self.saving)
                            .disabled(!dirty || !all_valid || self.saving)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        flag_on, ingredient_choices, parse_quantity, save_body, save_error_key, search_query, FLAG,
    };
    use contracts::erp::product::v1::Product;
    use contracts::hub::feature::v1::FeatureResolution;
    use rtylr_api::{contracts, ApiError};
    use std::collections::BTreeMap;

    #[test]
    fn reads_quantities_like_the_web() {
        assert_eq!(parse_quantity("0.25"), Some(0.25));
        assert_eq!(parse_quantity(" 2 "), Some(2.0));
        assert_eq!(parse_quantity("0,018"), Some(0.018));
        assert_eq!(
            parse_quantity("\u{0660}\u{066B}\u{0662}\u{0665}"),
            Some(0.25)
        );
        assert_eq!(parse_quantity("\u{06F1}"), Some(1.0));
        for bad in [
            "", "0", "0.000", "-1", "1.2345", "1.", ".5", "1.2.3", "1e3", "abc",
        ] {
            assert_eq!(parse_quantity(bad), None, "{bad:?}");
        }
        assert_eq!(parse_quantity("99999999999.999"), Some(99_999_999_999.999));
        assert_eq!(parse_quantity("100000000000"), None);
        assert_eq!(parse_quantity(&"9".repeat(400)), None);
    }

    #[test]
    fn names_the_reason_a_save_was_refused() {
        let http = |status, message: &str| ApiError::Http {
            status,
            message: Some(message.to_string()),
        };
        assert_eq!(
            save_error_key(&http(409, "stale")),
            "erp.products.recipe.errors.conflict"
        );
        assert_eq!(
            save_error_key(&http(400, "Ingredient not found")),
            "erp.products.recipe.errors.ingredientNotFound"
        );
        assert_eq!(
            save_error_key(&http(400, "An ingredient has its own recipe")),
            "erp.products.recipe.errors.ingredientHasRecipe"
        );
        assert_eq!(
            save_error_key(&http(400, "something else")),
            "erp.products.recipe.errors.saveFailed"
        );
        assert_eq!(
            save_error_key(&ApiError::Network("down".into())),
            "erp.products.recipe.errors.saveFailed"
        );
    }

    #[test]
    fn saves_only_when_every_quantity_is_valid() {
        let body = save_body(3, &[(7, "0.25"), (9, "1")]).expect("valid");
        assert_eq!(body.base_version, 3);
        let sent: Vec<(i64, f64)> = body
            .lines
            .iter()
            .map(|l| (l.ingredient_product_id.get(), l.quantity))
            .collect();
        assert_eq!(sent, vec![(7, 0.25), (9, 1.0)]);
        assert!(save_body(3, &[(7, "0.25"), (9, "0")]).is_none());
        assert!(save_body(1, &[]).expect("removing").lines.is_empty());
    }

    #[test]
    fn offers_neither_the_product_nor_ingredients_already_listed() {
        let product = |id: i64, name: &str, unit: &str| Product {
            id: id.into(),
            name: name.into(),
            unit: unit.into(),
            ..Product::default()
        };
        let products = vec![
            product(1, "Latte", ""),
            product(2, "Milk", "l"),
            product(3, "Beans", "kg"),
            product(4, "Cup", " "),
        ];
        let choices: Vec<(String, String)> = ingredient_choices(&products, 1, &[3])
            .into_iter()
            .map(|c| (c.value, c.title.to_string()))
            .collect();
        assert_eq!(
            choices,
            vec![
                ("2".to_string(), "Milk (l)".to_string()),
                ("4".to_string(), "Cup".to_string()),
            ]
        );
    }

    #[test]
    fn searches_one_page_on_the_server() {
        let q = search_query("  oat milk ");
        assert_eq!(q.search.as_deref(), Some("oat milk"));
        assert_eq!((q.limit, q.offset), (Some(20), Some(0)));
        assert_eq!(search_query("   ").search, None);
    }

    #[test]
    fn shows_only_while_the_flag_is_on() {
        let with = |enabled| {
            BTreeMap::from([(
                FLAG.to_string(),
                FeatureResolution {
                    key: FLAG.into(),
                    enabled,
                    variant: String::new(),
                },
            )])
        };
        assert!(flag_on(&with(true)));
        assert!(!flag_on(&with(false)));
        assert!(!flag_on(&BTreeMap::new()));
    }
}

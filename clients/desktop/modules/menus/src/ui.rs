//! Small widgets the menu screens share that `rtylr_ui::widgets` doesn't
//! have yet: a branch picker, segmented control, switch row, image thumbs,
//! star ratings, and the pick-a-file-then-upload flow.

use crate::api::{self, Branch};
use crate::logic;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState, TextareaState},
    menu::{DropdownMenu as _, PopupMenuItem},
    switch::Switch,
    Icon,
};
use rtylr_ui::prelude::*;
use std::rc::Rc;

pub type OnBranch = Rc<dyn Fn(i64, &mut Window, &mut App)>;

/// The branch dropdown every menu screen shows: "Default brand" (0) and
/// each branch.
pub fn branch_picker(id: &'static str, branches: &[Branch], selected: i64, on_select: OnBranch) -> AnyElement {
    let label = branches
        .iter()
        .find(|b| b.id == selected)
        .map(|b| b.name.clone())
        .unwrap_or_else(|| t("design.studio.defaultBranch"));
    let mut options = vec![(0i64, t("design.studio.defaultBranch"))];
    options.extend(branches.iter().map(|b| (b.id, b.name.clone())));
    Button::new(id)
        .outline()
        .small()
        .label(label)
        .dropdown_caret(true)
        .accessibility_label(t("design.studio.branchLabel"))
        .dropdown_menu(move |mut menu, _, _| {
            for (value, name) in options.clone() {
                let on_select = on_select.clone();
                menu = menu.item(
                    PopupMenuItem::new(name)
                        .checked(value == selected)
                        .on_click(move |_, window, cx| on_select(value, window, cx)),
                );
            }
            menu
        })
        .into_any_element()
}

/// A plain dropdown over string options.
pub fn choice_picker(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    options: Vec<(String, String)>,
    selected: &str,
    on_select: Rc<dyn Fn(&str, &mut Window, &mut App)>,
) -> AnyElement {
    let selected = selected.to_string();
    Button::new(id)
        .outline()
        .small()
        .label(label)
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _, _| {
            for (value, name) in options.clone() {
                let on_select = on_select.clone();
                menu = menu.item(
                    PopupMenuItem::new(name)
                        .checked(value == selected)
                        .on_click(move |_, window, cx| on_select(&value, window, cx)),
                );
            }
            menu
        })
        .into_any_element()
}

/// Buttons acting as one choice, like the web's segmented tabs.
pub fn segmented(
    id: &'static str,
    label: Option<SharedString>,
    options: Vec<(&'static str, String)>,
    current: &str,
    on_change: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    cx: &App,
) -> AnyElement {
    let row = h_flex().flex_row_dir(cx).flex_wrap().gap_1().children(options.into_iter().map(|(value, text)| {
        let on_change = on_change.clone();
        Button::new(SharedString::from(format!("{id}-{value}")))
            .small()
            .label(text)
            .when(value == current, |b| b.primary())
            .when(value != current, |b| b.outline())
            .on_click(move |_, window, cx| on_change(value, window, cx))
    }));
    v_flex()
        .gap_1()
        .when_some(label, |this, l| this.child(caption(l, cx)))
        .child(row)
        .into_any_element()
}

pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xs().font_medium().text_color(cx.theme().muted_foreground).text_start(cx).child(text.into())
}

pub fn switch_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    hint: Option<String>,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    h_flex()
        .flex_row_dir(cx)
        .w_full()
        .justify_between()
        .items_center()
        .gap_3()
        .py_1()
        .child(
            v_flex()
                .min_w_0()
                .child(div().text_sm().font_medium().text_start(cx).child(label.clone()))
                .when_some(hint, |this, h| this.child(widgets::muted(h, cx).text_xs())),
        )
        .child(
            Switch::new(id)
                .checked(checked)
                .disabled(disabled)
                .accessibility_label(label)
                .on_change(move |v, window, cx| on_change(*v, window, cx)),
        )
        .into_any_element()
}

/// A CDN image, or a placeholder icon when there is none.
pub fn thumb(raw: &str, w: f32, h: f32, cx: &App) -> AnyElement {
    let base = client(cx).base_url();
    let frame = div()
        .w(px(w))
        .h(px(h))
        .flex_shrink_0()
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted);
    match logic::cdn_image_url(raw, &base) {
        Some(url) => frame.child(img(url).size_full().object_fit(ObjectFit::Cover)).into_any_element(),
        None => frame
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(IconName::ImagePlus).text_color(cx.theme().muted_foreground))
            .into_any_element(),
    }
}

pub fn stars(rating: i32, cx: &App) -> AnyElement {
    h_flex()
        .flex_row_dir(cx)
        .gap_0p5()
        .children((0..5).map(|i| {
            Icon::new(if i < rating { IconName::StarFill } else { IconName::Star })
                .small()
                .text_color(gpui_kit::rgb(0xf59e0b))
        }))
        .into_any_element()
}

pub fn input(window: &mut Window, cx: &mut App, placeholder: impl Into<SharedString>, value: &str) -> Entity<InputState> {
    let placeholder = placeholder.into();
    let value = value.to_string();
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(value))
}

pub fn textarea(
    window: &mut Window,
    cx: &mut App,
    placeholder: impl Into<SharedString>,
    value: &str,
    rows: usize,
) -> Entity<TextareaState> {
    let placeholder = placeholder.into();
    let value = value.to_string();
    cx.new(|cx| TextareaState::new(window, cx).rows(rows).placeholder(placeholder).default_value(value))
}

pub fn value(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().to_string()
}

pub fn set_value(state: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    let value = value.to_string();
    state.update(cx, |s, cx| s.set_value(value, window, cx));
}

pub fn text_field(label: impl Into<SharedString>, state: &Entity<InputState>, cx: &App) -> AnyElement {
    widgets::field(label, Input::new(state), None, cx).into_any_element()
}

pub fn copy_to_clipboard(text: &str, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    notify::success(window, t("design.menuApp.linkCopied"), cx);
}

/// A read-only URL row with copy and open-in-browser buttons.
pub fn link_row(id: &'static str, caption_key: &str, url: &str, cx: &App) -> AnyElement {
    let copy_url = url.to_string();
    let open_url = url.to_string();
    widgets::card(cx)
        .child(
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    v_flex()
                        .min_w_0()
                        .gap_0p5()
                        .child(caption(t(caption_key), cx))
                        .child(div().text_sm().font_family("monospace").truncate().child(url.to_string())),
                )
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .gap_2()
                        .child(
                            Button::new(SharedString::from(format!("{id}-copy")))
                                .outline()
                                .small()
                                .icon(IconName::Copy)
                                .label(t("design.studio.copyAction"))
                                .on_click(move |_, window, cx| copy_to_clipboard(&copy_url, window, cx)),
                        )
                        .child(
                            Button::new(SharedString::from(format!("{id}-open")))
                                .outline()
                                .small()
                                .icon(IconName::ExternalLink)
                                .label(t("design.menuApp.openLiveMenu"))
                                .on_click(move |_, _, cx| cx.open_url(&open_url)),
                        ),
                ),
        )
        .into_any_element()
}

/// Outcome of [`pick_and_upload`]; `None` when the person closed the picker.
pub type Picked = Option<Result<String, ApiError>>;

/// Opens the native file picker for one image and uploads it publicly, the
/// way the web's hidden `<input type="file">` + `uploadAsset` does.
pub fn pick_and_upload<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Picked, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(t("menu.uploadPhoto").into()),
    });
    let client = client(cx);
    cx.spawn_in(window, async move |this, cx| {
        let path = match paths.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                log::warn!("file picker failed: {e}");
                None
            }
            _ => None,
        };
        let result = match path {
            Some(path) => Some(cx.background_spawn(async move { api::upload_public_image(&client, &path) }).await),
            None => None,
        };
        let _ = this.update_in(cx, |view, window, cx| {
            done(view, result, window, cx);
            cx.notify();
        });
    })
}

/// A grid of cards that wraps on narrow windows.
pub fn grid(children: Vec<AnyElement>, min_w: f32, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_3()
        .items_start()
        .children(children.into_iter().map(|c| div().flex_1().min_w(px(min_w)).child(c)))
}

//! App rail, module sidebar, header and the routed page.

use crate::modules;
use crate::pages;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    Icon,
};
use rtylr_ui::module::{ModuleSpec, NavItem};
use rtylr_ui::prelude::*;
use rtylr_ui::router::{navigator, Navigated};
use rtylr_ui::state::AppState;

pub struct Shell {
    path: String,
    page: AnyView,
    _subs: Vec<Subscription>,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let nav = navigator(cx);
        let subs = vec![
            cx.subscribe_in(&nav, window, |shell, _, Navigated(path), window, cx| {
                shell.open(path.clone(), window, cx);
            }),
            cx.observe_global::<AppState>(|_, cx| cx.notify()),
        ];
        let path = rtylr_ui::router::current_path(cx);
        let page = build_page(&path, window, cx);
        Self {
            path,
            page,
            _subs: subs,
        }
    }

    fn open(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.page = build_page(&path, window, cx);
        rtylr_ui::state::update_settings(cx, |s| s.last_route = Some(path.clone()));
        self.path = path;
        cx.notify();
    }
}

fn active_module<'a>(path: &str, cx: &'a App) -> Option<&'a ModuleSpec> {
    // Longest prefix wins so `/settings/erp` can belong to ERP over Settings.
    modules::all(cx)
        .iter()
        .filter(|m| m.owns(path))
        .max_by_key(|m| {
            m.prefixes
                .iter()
                .filter(|p| owns_prefix(p, path))
                .map(|p| p.len())
                .max()
        })
}

fn owns_prefix(prefix: &str, path: &str) -> bool {
    let bare = path.split('?').next().unwrap_or(path);
    bare == prefix || bare.starts_with(&format!("{}/", prefix.trim_end_matches('/')))
}

fn build_page(path: &str, window: &mut Window, cx: &mut App) -> AnyView {
    let access = effective_access(cx).cloned();
    let found = modules::all(cx).iter().find_map(|m| {
        m.find_route(path)
            .map(|(r, matched)| (r.guard, r.build, matched))
    });
    match found {
        Some((guard, build, matched)) if guard.allows(access.as_ref()) => {
            build(&matched, window, cx)
        }
        Some(_) => pages::no_access(window, cx),
        None => pages::not_found(window, cx),
    }
}

fn nav_active(item_path: &str, path: &str) -> bool {
    let bare = path.split('?').next().unwrap_or(path);
    bare == item_path
        || (item_path.matches('/').count() > 1 && bare.starts_with(&format!("{item_path}/")))
}

impl Shell {
    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let access = effective_access(cx).cloned();
        let active = active_module(&self.path, cx).map(|m| m.id);
        let mut entries: Vec<(&'static str, SharedString, IconName, u32, bool, String)> =
            modules::all(cx)
                .iter()
                .filter_map(|m| {
                    let rail = m.rail.as_ref()?;
                    if !rail.guard.allows(access.as_ref()) {
                        return None;
                    }
                    let home = (rail.home)(access.as_ref())?;
                    Some((
                        m.id,
                        t(rail.label).into(),
                        rail.icon.clone(),
                        rail.order,
                        rail.bottom,
                        home,
                    ))
                })
                .collect();
        entries.sort_by_key(|e| (e.4, e.3));
        let button = |(id, label, icon, _, _, home): (
            &'static str,
            SharedString,
            IconName,
            u32,
            bool,
            String,
        )| {
            Button::new(SharedString::from(format!("rail-{id}")))
                .ghost()
                .icon(Icon::new(icon))
                .selected(active == Some(id))
                .tooltip(label.clone())
                .accessibility_label(label)
                .on_click(move |_, _, cx| navigate(home.clone(), cx))
        };
        let (bottom, top): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.4);
        v_flex()
            .h_full()
            .w(px(56.))
            .py_3()
            .items_center()
            .justify_between()
            .border_e(px(1.), cx)
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(
                v_flex()
                    .gap_1()
                    .items_center()
                    .children(top.into_iter().map(button)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .items_center()
                    .children(bottom.into_iter().map(button)),
            )
    }

    fn render_sidebar(&self, module: &ModuleSpec, cx: &App) -> Option<AnyElement> {
        let access = effective_access(cx).cloned();
        let path = self.path.clone();
        let item = |ix: usize, item: &NavItem, cx: &App| {
            let active = nav_active(item.path, &path);
            let target = item.path.to_string();
            h_flex()
                .id(SharedString::from(format!("nav-{ix}-{}", item.path)))
                .flex_row_dir(cx)
                .w_full()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .when(active, |this| {
                    this.bg(cx.theme().sidebar_accent)
                        .text_color(cx.theme().sidebar_accent_foreground)
                        .font_medium()
                })
                .when(!active, |this| {
                    this.hover(|s| s.bg(cx.theme().sidebar_accent.opacity(0.5)))
                })
                .child(Icon::new(item.icon.clone()).size_4())
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_start(cx)
                        .child(t(item.label)),
                )
                .on_click(move |_, _, cx| navigate(target.clone(), cx))
        };
        let sections: Vec<AnyElement> = module
            .sidebar
            .iter()
            .enumerate()
            .filter_map(|(sx, section)| {
                let items: Vec<AnyElement> = section
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.guard.allows(access.as_ref()))
                    .map(|(ix, i)| item(sx * 100 + ix, i, cx).into_any_element())
                    .collect();
                if items.is_empty() {
                    return None;
                }
                Some(
                    v_flex()
                        .gap_0p5()
                        .when_some(section.title, |this, title| {
                            this.child(
                                div()
                                    .px_2()
                                    .pt_3()
                                    .pb_1()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(cx.theme().muted_foreground)
                                    .text_start(cx)
                                    .child(t(title)),
                            )
                        })
                        .children(items)
                        .into_any_element(),
                )
            })
            .collect();
        if sections.is_empty() {
            return None;
        }
        let title = module.rail.as_ref().map(|r| t(r.label)).unwrap_or_default();
        Some(
            v_flex()
                .id("module-sidebar")
                .h_full()
                .w(px(232.))
                .p_2()
                .gap_1()
                .overflow_y_scroll()
                .border_e(px(1.), cx)
                .border_color(cx.theme().border)
                .bg(cx.theme().sidebar)
                .child(
                    div()
                        .px_2()
                        .py_2()
                        .font_semibold()
                        .text_start(cx)
                        .child(title),
                )
                .children(sections)
                .into_any_element(),
        )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = navigator(cx).read(cx);
        let (can_back, can_forward) = (nav.can_go_back(), nav.can_go_forward());
        let rtl = rtylr_core::i18n::language().is_rtl();
        let (back_icon, forward_icon) = if rtl {
            (IconName::ChevronRight, IconName::ChevronLeft)
        } else {
            (IconName::ChevronLeft, IconName::ChevronRight)
        };
        let business = rtylr_ui::state::business_name(cx);
        let name = user(cx).map(|u| u.full_name.clone()).unwrap_or_default();
        h_flex()
            .flex_row_dir(cx)
            .h(px(48.))
            .px_3()
            .gap_2()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .child(
                        Button::new("nav-back")
                            .ghost()
                            .small()
                            .icon(Icon::new(back_icon))
                            .disabled(!can_back)
                            .tooltip(t("desktop.actions.back"))
                            .on_click(|_, _, cx| rtylr_ui::router::back(cx)),
                    )
                    .child(
                        Button::new("nav-forward")
                            .ghost()
                            .small()
                            .icon(Icon::new(forward_icon))
                            .disabled(!can_forward)
                            .tooltip(t("desktop.actions.forward"))
                            .on_click(|_, _, cx| rtylr_ui::router::forward(cx)),
                    ),
            )
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_3()
                    .items_center()
                    .child(widgets::muted(business, cx))
                    .child(
                        Button::new("account")
                            .ghost()
                            .small()
                            .icon(Icon::new(IconName::CircleUser))
                            .label(name)
                            .on_click(|_, _, cx| navigate("/account", cx)),
                    ),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let module = active_module(&self.path, cx);
        let immersive = module.is_some_and(|m| m.immersive);
        let collapsed = rtylr_ui::state::settings(cx).sidebar_collapsed;
        let sidebar = match module {
            Some(m) if !immersive && !collapsed => self.render_sidebar(m, cx),
            _ => None,
        };
        h_flex()
            .flex_row_dir(cx)
            .size_full()
            .when(!immersive, |this| this.child(self.render_rail(cx)))
            .children(sidebar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(!immersive, |this| this.child(self.render_header(cx)))
                    .child(div().flex_1().min_h_0().child(self.page.clone())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::nav_active;

    #[test]
    fn nav_items_highlight_their_subpages_but_not_siblings() {
        assert!(nav_active("/erp/products", "/erp/products/7"));
        assert!(nav_active("/erp", "/erp"));
        assert!(!nav_active("/erp", "/erp/products"));
        assert!(!nav_active("/erp/products", "/erp/products-archive"));
    }
}

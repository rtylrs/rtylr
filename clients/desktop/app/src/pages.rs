//! Screens the shell owns: home, account and the routing fallbacks.

use crate::modules;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
    Icon,
};
use rtylr_core::settings::ThemePreference;
use rtylr_core::Language;
use rtylr_ui::prelude::*;
use rtylr_ui::state::AppState;

actions!(desktop, [SignOut]);

pub fn module() -> ModuleSpec {
    ModuleSpec {
        id: "core",
        prefixes: &["/", "/account"],
        rail: Some(RailEntry {
            label: "common.portal.home",
            icon: IconName::House,
            order: 0,
            bottom: false,
            guard: Guard::Always,
            home: |_| Some("/".into()),
        }),
        sidebar: vec![],
        routes: vec![
            RouteSpec::new("/", Guard::Always, |_, _, cx| cx.new(Home::new).into()),
            RouteSpec::new("/account", Guard::Always, |_, window, cx| {
                cx.new(|cx| Account::new(window, cx)).into()
            }),
        ],
        immersive: false,
    }
}

struct Message {
    icon: IconName,
    title: &'static str,
    body: &'static str,
}

impl Render for Message {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .justify_center()
            .child(widgets::empty_state(
                self.icon.clone(),
                t(self.title),
                Some(t(self.body).into()),
                Some(
                    Button::new("go-home")
                        .outline()
                        .label(t("common.portal.home"))
                        .on_click(|_, _, cx| navigate("/", cx))
                        .into_any_element(),
                ),
                cx,
            ))
    }
}

pub fn not_found(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Message {
        icon: IconName::MapPinOff,
        title: "desktop.shell.notFoundTitle",
        body: "desktop.shell.notFoundBody",
    })
    .into()
}

pub fn no_access(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Message {
        icon: IconName::Lock,
        title: "desktop.shell.noAccessTitle",
        body: "desktop.shell.noAccessBody",
    })
    .into()
}

struct Home;

impl Home {
    fn new(_: &mut Context<Self>) -> Self {
        Self
    }
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let access = effective_access(cx).cloned();
        let name = user(cx).map(|u| u.full_name.clone()).unwrap_or_default();
        let mut apps: Vec<(u32, &'static str, SharedString, IconName, String)> = modules::all(cx)
            .iter()
            .filter(|m| m.id != "core")
            .filter_map(|m| {
                let rail = m.rail.as_ref().filter(|r| !r.bottom)?;
                if !rail.guard.allows(access.as_ref()) {
                    return None;
                }
                Some((
                    rail.order,
                    m.id,
                    t(rail.label).into(),
                    rail.icon.clone(),
                    (rail.home)(access.as_ref())?,
                ))
            })
            .collect();
        apps.sort_by_key(|a| a.0);
        let body = if apps.is_empty() {
            widgets::empty_state(
                IconName::LayoutGrid,
                t("desktop.home.noApps"),
                None,
                None,
                cx,
            )
            .into_any_element()
        } else {
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .gap_3()
                .children(apps.into_iter().map(|(_, id, label, icon, home)| {
                    widgets::card(cx)
                        .id(SharedString::from(format!("app-{id}")))
                        .w(px(200.))
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().accent))
                        .child(Icon::new(icon).size_6())
                        .child(div().font_semibold().text_start(cx).child(label))
                        .on_click(move |_, _, cx| navigate(home.clone(), cx))
                }))
                .into_any_element()
        };
        widgets::page(
            "home",
            widgets::page_header(
                t_args("desktop.home.greeting", &[("name", &name)]),
                Some(t("desktop.home.subtitle").into()),
                vec![],
                cx,
            ),
            body,
        )
    }
}

struct Account {
    server: Entity<InputState>,
}

impl Account {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let url = settings(cx).api_url.clone();
        let server = cx.new(|cx| InputState::new(window, cx).default_value(url));
        Self { server }
    }

    fn set_language(lang: Language, cx: &mut App) {
        rtylr_ui::state::update_settings(cx, |s| s.language = lang);
        crate::apply_language(lang, cx);
    }

    fn set_theme(pref: ThemePreference, window: &mut Window, cx: &mut App) {
        rtylr_ui::state::update_settings(cx, |s| s.theme = pref);
        crate::apply_theme(pref, window, cx);
    }

    fn save_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self
            .server
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        if !url.starts_with("https://") && !url.starts_with("http://localhost") {
            notify::error(window, t("desktop.errors.generic"), cx);
            return;
        }
        rtylr_ui::state::update_settings(cx, |s| s.api_url = url.clone());
        cx.global::<AppState>().client.set_base_url(url);
        // A different server means a different session.
        window.dispatch_action(Box::new(SignOut), cx);
    }
}

impl Render for Account {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let u = user(cx).cloned();
        let current_lang = rtylr_core::i18n::language();
        let theme = settings(cx).theme;
        let profile = widgets::card(cx)
            .child(widgets::section_title(t("desktop.account.profile"), cx))
            .when_some(u, |this, u| {
                this.child(widgets::key_value(
                    t("desktop.account.name"),
                    u.full_name,
                    cx,
                ))
                .child(widgets::key_value(t("desktop.account.email"), u.email, cx))
                .child(widgets::key_value(
                    t("desktop.account.business"),
                    u.business_name,
                    cx,
                ))
            });
        let languages = h_flex()
            .flex_row_dir(cx)
            .gap_2()
            .children(Language::ALL.map(|lang| {
                Button::new(SharedString::from(format!("lang-{}", lang.code())))
                    .small()
                    .label(lang.native_name())
                    .selected(lang == current_lang)
                    .when(lang == current_lang, |b| b.primary())
                    .when(lang != current_lang, |b| b.outline())
                    .on_click(move |_, _, cx| Self::set_language(lang, cx))
            }));
        let themes = h_flex().flex_row_dir(cx).gap_2().children(
            [
                (ThemePreference::System, "desktop.account.themeSystem"),
                (ThemePreference::Light, "desktop.account.themeLight"),
                (ThemePreference::Dark, "desktop.account.themeDark"),
            ]
            .map(|(pref, key)| {
                Button::new(SharedString::from(format!("theme-{key}")))
                    .small()
                    .label(t(key))
                    .when(pref == theme, |b| b.primary())
                    .when(pref != theme, |b| b.outline())
                    .on_click(move |_, window, cx| Self::set_theme(pref, window, cx))
            }),
        );
        let preferences = widgets::card(cx)
            .child(widgets::section_title(t("desktop.account.preferences"), cx))
            .child(widgets::field(
                t("desktop.account.language"),
                languages,
                None,
                cx,
            ))
            .child(widgets::field(t("desktop.account.theme"), themes, None, cx))
            .child(widgets::field_hint(
                t("desktop.account.server"),
                h_flex()
                    .flex_row_dir(cx)
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.server)))
                    .child(
                        Button::new("save-server")
                            .outline()
                            .label(t("common.save"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_server(window, cx)),
                            ),
                    ),
                t("desktop.account.serverHint"),
                cx,
            ));
        widgets::page(
            "account",
            widgets::page_header(
                t("desktop.account.title"),
                Some(
                    t_args(
                        "desktop.account.version",
                        &[("version", env!("CARGO_PKG_VERSION"))],
                    )
                    .into(),
                ),
                vec![Button::new("sign-out")
                    .danger()
                    .label(t("desktop.actions.signOut"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(SignOut), cx))
                    .into_any_element()],
                cx,
            ),
            widgets::readable(720., cx)
                .child(profile)
                .child(preferences),
        )
    }
}

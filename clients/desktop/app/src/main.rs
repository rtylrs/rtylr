#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod login;
mod modules;
mod pages;
mod session;
mod shell;
mod updater;

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;
use rtylr_api::Client;
use rtylr_core::settings::{Settings, ThemePreference};
use rtylr_ui::state::AppState;

actions!(rtylr, [Quit, GoBack, GoForward]);

pub fn apply_language(lang: rtylr_core::Language, cx: &mut App) {
    rtylr_core::i18n::set_language(lang);
    let dir = if lang.is_rtl() {
        gpui_kit::base::LayoutDirection::Rtl
    } else {
        gpui_kit::base::LayoutDirection::Ltr
    };
    dir.set_global(cx);
    cx.refresh_windows();
}

pub fn apply_theme(pref: ThemePreference, window: &mut Window, cx: &mut App) {
    let mode = match pref {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
        ThemePreference::System => match window.appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            _ => ThemeMode::Light,
        },
    };
    Theme::change(mode, Some(window), cx);
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let settings = Settings::load();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            let client = Client::new(settings.api_url.clone());
            client.set_tokens(rtylr_core::secrets::load_tokens());
            let theme = settings.theme;
            let start = std::env::var("RTYLR_ROUTE")
                .ok()
                .filter(|_| cfg!(debug_assertions))
                .or_else(|| settings.last_route.clone())
                .unwrap_or_else(|| "/".into());
            let language = std::env::var("RTYLR_LANG")
                .ok()
                .filter(|_| cfg!(debug_assertions))
                .and_then(|l| rtylr_core::Language::from_code(&l))
                .unwrap_or(settings.language);
            cx.set_global(AppState {
                client,
                user: None,
                settings,
            });
            apply_language(language, cx);
            rtylr_ui::router::init(&start, cx);

            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_action(|_: &GoBack, cx| rtylr_ui::router::back(cx));
            cx.on_action(|_: &GoForward, cx| rtylr_ui::router::forward(cx));
            #[cfg(target_os = "macos")]
            let (quit, back, forward) = ("cmd-q", "cmd-[", "cmd-]");
            #[cfg(not(target_os = "macos"))]
            let (quit, back, forward) = ("ctrl-q", "ctrl-[", "ctrl-]");
            cx.bind_keys([
                KeyBinding::new(quit, Quit, None),
                KeyBinding::new(back, GoBack, None),
                KeyBinding::new(forward, GoForward, None),
                KeyBinding::new("alt-left", GoBack, None),
                KeyBinding::new("alt-right", GoForward, None),
            ]);
            modules::init(cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1360.), px(860.)), cx)),
                window_min_size: Some(size(px(960.), px(640.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(rtylr_core::t("desktop.appName").into()),
                    ..Default::default()
                }),
                app_id: Some("com.rtylr.desktop".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                apply_theme(theme, window, cx);
                cx.new(|cx| session::Workspace::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

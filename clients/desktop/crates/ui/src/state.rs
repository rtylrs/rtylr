//! Process-wide app state: the API client, the signed-in user and settings.
//! Views that depend on it call `cx.observe_global::<AppState>(..)`.

use gpui_kit::{App, Global};
use rtylr_api::Client;
use rtylr_core::access::{self, CurrentUser, EffectiveAccess};
use rtylr_core::settings::Settings;

pub struct AppState {
    pub client: Client,
    pub user: Option<CurrentUser>,
    pub settings: Settings,
}

impl Global for AppState {}

pub fn client(cx: &App) -> Client {
    cx.global::<AppState>().client.clone()
}

pub fn user(cx: &App) -> Option<&CurrentUser> {
    cx.global::<AppState>().user.as_ref()
}

pub fn effective_access(cx: &App) -> Option<&EffectiveAccess> {
    user(cx).and_then(|u| u.effective_access.as_ref())
}

/// UI gate only; the server authorizes every request.
pub fn can(cx: &App, permission: &str) -> bool {
    access::can(effective_access(cx), permission)
}

pub fn can_any(cx: &App, permissions: &[&str]) -> bool {
    access::can_any(effective_access(cx), permissions)
}

pub fn has_app(cx: &App, app_id: &str) -> bool {
    access::has_app(effective_access(cx), app_id)
}

pub fn settings(cx: &App) -> &Settings {
    &cx.global::<AppState>().settings
}

/// Mutates and persists settings.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    let state = cx.global_mut::<AppState>();
    f(&mut state.settings);
    state.settings.save();
}

/// Name of the business the session is scoped to.
pub fn business_name(cx: &App) -> String {
    user(cx)
        .map(|u| u.business_name.clone())
        .unwrap_or_default()
}

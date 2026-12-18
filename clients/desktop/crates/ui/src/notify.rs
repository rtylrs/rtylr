//! Toasts and confirmations.

use crate::load::error_message;
use gpui_kit::component::{
    button::ButtonVariant, dialog::DialogButtonProps, notification::Notification, WindowExt as _,
};
use gpui_kit::*;
use rtylr_api::ApiError;
use rtylr_core::t;

pub fn success(window: &mut Window, message: impl Into<SharedString>, cx: &mut App) {
    window.push_notification(Notification::success(message), cx);
}

pub fn info(window: &mut Window, message: impl Into<SharedString>, cx: &mut App) {
    window.push_notification(Notification::info(message), cx);
}

pub fn error(window: &mut Window, message: impl Into<SharedString>, cx: &mut App) {
    window.push_notification(Notification::error(message), cx);
}

pub fn api_error(window: &mut Window, e: &ApiError, cx: &mut App) {
    error(window, error_message(e), cx);
}

/// Asks before a destructive or irreversible action; `on_confirm` runs only
/// when the person confirms.
pub fn confirm(
    window: &mut Window,
    cx: &mut App,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    destructive: bool,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
) {
    let title: SharedString = title.into();
    let body: SharedString = body.into();
    let on_confirm = std::rc::Rc::new(on_confirm);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let on_confirm = on_confirm.clone();
        dialog
            .title(title.clone())
            .child(body.clone())
            .confirm()
            .button_props(
                DialogButtonProps::default()
                    .ok_text(t("common.confirm"))
                    .cancel_text(t("common.cancel"))
                    .ok_variant(if destructive {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Primary
                    }),
            )
            .on_ok(move |_, window, cx| {
                on_confirm(window, cx);
                true
            })
    });
}

//! One module per Flow screen (or group of small screens).

pub mod archive;
pub mod calendar;
pub mod cycles;
pub mod inbox;
pub mod insights;
pub mod lists;
pub mod milestones;
pub mod people;
pub mod project;
pub mod projects;
pub mod quick_create;
pub mod settings;
pub mod start;
pub mod task_detail;
pub mod time;
pub mod timeline;
pub mod views;

use rtylr_ui::prelude::*;

/// A Flow screen that has not been brought to the desktop yet.
pub fn not_on_desktop(title: &str, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .child(crate::ui::header(t(title), None, vec![], cx))
        .child(widgets::empty_state(
            IconName::Monitor,
            t("desktop.shell.notOnDesktopTitle"),
            Some(t("desktop.shell.notOnDesktopBody").into()),
            None,
            cx,
        ))
        .into_any_element()
}

/// Declares a placeholder page struct for a screen not ported yet.
#[macro_export]
macro_rules! placeholder_page {
    ($name:ident, $title:expr) => {
        pub struct $name {
            focus: FocusHandle,
        }
        impl $name {
            pub fn new(_: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
                $crate::keys::ensure(cx);
                Self {
                    focus: cx.focus_handle(),
                }
            }
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                $crate::ui::page_root(&self.focus, None)
                    .child($crate::pages::not_on_desktop($title, cx))
            }
        }
    };
}

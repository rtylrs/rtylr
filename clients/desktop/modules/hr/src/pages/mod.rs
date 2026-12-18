//! HR and Recruit admin screens, one file per product area.

pub mod leave;
pub mod lifecycle;
pub mod overview;
pub mod payroll;
pub mod people;
pub mod performance;
pub mod recruit;
pub mod shifts;
pub mod time;

use rtylr_ui::prelude::*;

/// Shown for a screen that has not been ported yet.
pub struct Pending {
    title: &'static str,
}

impl Render for Pending {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::page(
            "pending",
            widgets::page_header(t(self.title), None, vec![], cx),
            widgets::empty_state(
                IconName::Monitor,
                t("desktop.shell.notOnDesktopTitle"),
                Some(t("desktop.shell.notOnDesktopBody").into()),
                None,
                cx,
            ),
        )
    }
}

pub fn pending(title: &'static str, cx: &mut App) -> AnyView {
    cx.new(|_| Pending { title }).into()
}

/// `pending_page!(name, "title.key")` defines a gated placeholder builder.
macro_rules! pending_page {
    ($($name:ident => $title:literal),* $(,)?) => {
        $(
            pub fn $name(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
                crate::config::gated(m, window, cx, |_, _, cx| crate::pages::pending($title, cx))
            }
        )*
    };
}
pub(crate) use pending_page;

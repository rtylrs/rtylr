//! CRM dashboard: how selling is going and what needs doing next.

use rtylr_ui::prelude::*;

pub fn page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    crate::kit::placeholder("crmNav.dashboard", cx)
}

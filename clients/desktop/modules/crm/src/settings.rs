//! CRM settings.

use rtylr_ui::prelude::*;

pub fn page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    crate::kit::placeholder("crmNav.settings", cx)
}

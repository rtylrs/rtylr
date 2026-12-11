//! Customer profile.

use rtylr_ui::prelude::*;

pub fn page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    crate::kit::placeholder("crm.customerProfile.pageTitle", cx)
}

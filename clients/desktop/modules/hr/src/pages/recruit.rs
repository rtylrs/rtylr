use rtylr_ui::prelude::*;

pub fn careers(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::pending("recruitAdmin.nav.careers", cx)
}

pub fn submissions(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::pending("recruitAdmin.nav.submissions", cx)
}

pub fn sections(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::pending("recruitAdmin.nav.sections", cx)
}

pub fn branding(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::pending("recruitAdmin.nav.branding", cx)
}

//! Email and SMS campaign editors.

use rtylr_ui::prelude::*;

pub fn email_page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    crate::kit::placeholder("crmNav.newEmailCampaign", cx)
}

pub fn sms_page(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    crate::kit::placeholder("crmNav.newSmsCampaign", cx)
}

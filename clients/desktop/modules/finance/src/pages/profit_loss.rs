use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::shared::placeholder("profit_loss", cx)
}

use rtylr_ui::prelude::*;

pub fn build(_: &RouteMatch, _: &mut Window, cx: &mut App) -> AnyView {
    super::shared::placeholder("expense_detail", cx)
}

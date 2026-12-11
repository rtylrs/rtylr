use rtylr_ui::prelude::*;

crate::placeholder_page!(StartPage, "flow.start.title");
crate::placeholder_page!(WebOnlyPage, "appNames.short.flow");

/// `/flow` sends people to their Flow home, as the web index route does.
pub struct Redirect;

impl Redirect {
    pub fn new(m: &RouteMatch, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = m
            .path
            .split_once('?')
            .map(|(_, q)| format!("?{q}"))
            .unwrap_or_default();
        let target =
            crate::routes::home(effective_access(cx)).unwrap_or_else(|| "/flow/start".into());
        cx.defer(move |cx| rtylr_ui::router::replace(format!("{target}{query}"), cx));
        Self
    }
}

impl Render for Redirect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::loading_state(cx)
    }
}

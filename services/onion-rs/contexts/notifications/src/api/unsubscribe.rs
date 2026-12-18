use super::*;
use crate::application::Inbox;
use axum::{
    extract::RawQuery,
    response::{Html, IntoResponse},
};
use onion_platform::{config::HUB_APP_URL, http::first_query_value};
use serde_json::Value;
use std::sync::LazyLock;

pub fn public_router(inbox: Inbox) -> Router {
    Router::new()
        .route("/hub/notification/v1/unsubscribe", get(show).post(confirm))
        .with_state(inbox)
}
async fn show(State(s): State<Inbox>, RawQuery(query): RawQuery) -> Response {
    let token = first_query_value(query.as_deref(), "token").unwrap_or_default();
    page(&s, &token, false).await
}
async fn confirm(State(s): State<Inbox>, req: Request) -> Response {
    let form = req
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| {
            v.trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        });
    let token = if form {
        read_limited_body(req.into_body(), 4096)
            .await
            .ok()
            .and_then(|bytes| first_query_value(std::str::from_utf8(&bytes).ok(), "token"))
    } else {
        None
    };
    page(&s, &token.unwrap_or_default(), true).await
}
async fn page(s: &Inbox, token: &str, confirm: bool) -> Response {
    match s.unsubscribe_link(token, confirm).await {
        Ok(Some((lang, event))) => render(
            StatusCode::OK,
            &lang,
            &event,
            if confirm { "" } else { token },
        ),
        Ok(None) => render(StatusCode::NOT_FOUND, "en", "", ""),
        Err(_) => render(StatusCode::INTERNAL_SERVER_ERROR, "en", "", ""),
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
        .replace('+', "&#43;")
}
fn render(status: StatusCode, lang: &str, event: &str, token: &str) -> Response {
    static EN: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../en.json")).unwrap());
    static AR: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../ar.json")).unwrap());
    static FR: LazyLock<Value> =
        LazyLock::new(|| serde_json::from_str(include_str!("../fr.json")).unwrap());
    let (lang, dir, copy) = match lang {
        "ar" => ("ar", "rtl", &*AR),
        "fr" => ("fr", "ltr", &*FR),
        _ => ("en", "ltr", &*EN),
    };
    let text = |key: &str| copy["unsubscribe"][key].as_str().unwrap_or_default();
    let label = copy["events"][event].as_str().unwrap_or(event);
    let (heading, message) = if !status.is_success() {
        ("InvalidTitle", "Invalid")
    } else if token.is_empty() {
        ("DoneTitle", "Done")
    } else {
        ("Title", "Ask")
    };
    let (before, rest) = include_str!("unsubscribe.html")
        .split_once("{{if .Token}}")
        .unwrap();
    let (form, after) = rest.split_once("{{end}}").unwrap();
    let body = format!(
        "{before}{}{after}",
        if token.is_empty() { "" } else { form }
    )
    .replace("{{.Lang}}", lang)
    .replace("{{.Dir}}", dir)
    .replace("{{.Copy.Title}}", &escape(text("Title")))
    .replace("{{.Heading}}", &escape(text(heading)))
    .replace("{{.Copy.Button}}", &escape(text("Button")))
    .replace("{{.Copy.Settings}}", &escape(text("Settings")))
    .replace(
        "{{.SettingsURL}}",
        &format!("{HUB_APP_URL}/settings/notifications"),
    )
    .replace("{{.Message}}", &escape(&text(message).replace("%s", label)))
    .replace("{{.Token}}", &escape(token));
    (status,[("cache-control","no-store"),("referrer-policy","no-referrer"),("x-frame-options","DENY"),
        ("content-security-policy","default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'")],Html(body)).into_response()
}

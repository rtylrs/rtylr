use super::*;
use crate::domain::delivery::DeliveryError;
use axum::response::IntoResponse;
use onion_platform::{email::escape, http::parse_query_i64};

pub async fn audience(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let segment = parse_query_i64(q.as_deref(), "segment_id")?;
    let (b, _) = resolve_identity(&s, &u).await?;
    let result = s
        .audience(b, (segment > 0).then_some(segment))
        .await
        .map_err(|e| match e {
            DeliveryError::MissingSegment => {
                onekit_error_response(StatusCode::NOT_FOUND, "Segment not found")
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to count the audience",
            ),
        })?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"eligible":result.members.len(),"total":result.total}),
    ))
}
pub async fn send(
    State(s): State<Arc<CampaignsService>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = raw
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid campaign ID"))?;
    require_campaign_permission(&u, "crm:campaigns:send")?;
    let (b, _) = resolve_identity(&s, &u).await?;
    let recipients=s.send(b,id).await.map_err(|e|{
        let (status,msg)=match e{
            DeliveryError::Missing=>(StatusCode::NOT_FOUND,"Campaign not found"),
            DeliveryError::Address=>(StatusCode::UNPROCESSABLE_ENTITY,"Add your business postal address in Settings > General first. Every marketing email must include it."),
            DeliveryError::Incomplete=>(StatusCode::UNPROCESSABLE_ENTITY,"Add a subject and a message before sending."),
            DeliveryError::Conflict=>(StatusCode::CONFLICT,"Only an unsent email campaign can be sent."),
            _=>(StatusCode::INTERNAL_SERVER_ERROR,"Failed to send the campaign")
        };
        onekit_error_response(status,msg)
    })?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"recipients":recipients}),
    ))
}
fn page(status: StatusCode, title: &str, message: &str, token: &str) -> Response {
    let form = if token.is_empty() {
        String::new()
    } else {
        format!(
            r#"<form method="post" action="?t={}"><button type="submit" style="margin-top:16px;padding:10px 18px;border:0;border-radius:8px;background:#111;color:#fff;font-size:15px;cursor:pointer">Unsubscribe</button></form>"#,
            escape(token)
        )
    };
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title></head><body style="margin:0;padding:48px 24px;font-family:Helvetica,Arial,sans-serif;background:#f6f6f6;color:#111"><main style="max-width:440px;margin:0 auto;background:#fff;border-radius:8px;padding:28px"><h1 style="font-size:20px;margin:0 0 8px">{title}</h1><p style="margin:0;line-height:1.5;color:#444">{message}</p>{form}</main></body></html>"#,
        title = escape(title),
        message = escape(message)
    );
    (
        status,
        [("cache-control", "no-store"), ("x-robots-tag", "noindex")],
        axum::response::Html(html),
    )
        .into_response()
}
pub async fn confirm(RawQuery(q): RawQuery) -> Response {
    page(StatusCode::OK,"Unsubscribe from marketing email?","You will stop receiving marketing email from this business. Order and account messages are not affected.",&first_query_value(q.as_deref(),"t").unwrap_or_default())
}
pub async fn unsubscribe(
    State(s): State<Arc<CampaignsService>>,
    RawQuery(q): RawQuery,
) -> Response {
    let Some((b, id)) = first_query_value(q.as_deref(), "t").and_then(|t| s.key.parse(&t)) else {
        return page(
            StatusCode::BAD_REQUEST,
            "This link is not valid",
            "The unsubscribe link is incomplete or has been changed. Use the link from the email.",
            "",
        );
    };
    if s.unsubscribe(b, id).await.is_err() {
        return page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong",
            "We could not unsubscribe you just now. Please try the link again in a few minutes.",
            "",
        );
    }
    page(
        StatusCode::OK,
        "You are unsubscribed",
        "You will no longer receive marketing email from this business.",
        "",
    )
}

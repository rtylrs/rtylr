use super::*;
use crate::{
    domain::{
        reports::{self, ScheduleOrder},
        Ranking,
    },
    reports::*,
};
use axum::extract::{Path, Request};
use onion_platform::http::{contract_body, parse_query_i32, ContractChecks};
use std::fmt::Write;
const CREATE: &str = "insights:reports:create";
fn bad(m: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, m)
}
fn options(q: Option<&str>) -> Result<(Ranking, String, String), Response> {
    let p = Ranking::new(
        parse_query_i32(q, "page")?,
        parse_query_i32(q, "limit")?,
        "",
        "",
    )
    .map_err(|e| bad(&e))?;
    let value = |k| {
        first_query_value(q, k)
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    Ok((p, value("sort_by"), value("sort_dir")))
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", raw)?;
    c.finish()?;
    Ok(id)
}
pub async fn templates(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (p, sort, dir) = options(q.as_deref())?;
    business(&s, &u, CREATE).await?;
    let kind = first_query_value(q.as_deref(), "type")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let result = reports::templates(p, &sort, &dir, &kind).map_err(|e| bad(&e))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn template(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    business(&s, &u, CREATE).await?;
    let template = reports::template(id)
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Report template not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetReportTemplateResponse {
            template: Some(Box::new(template)),
        },
    ))
}
pub async fn create_template(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateReportTemplateRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.required("description", &f.description);
    c.required("type", &f.r#type);
    c.nonempty_list("metrics", f.metrics.is_empty());
    c.required("format", &f.format);
    c.finish()?;
    business(&s, &u, CREATE).await?;
    if f.name.trim().is_empty() {
        return Err(bad("report template name is required"));
    }
    let template = ReportTemplate {
        name: f.name,
        description: f.description,
        r#type: f.r#type,
        metrics: f.metrics,
        format: f.format,
        ..Default::default()
    };
    Ok(json_response(
        StatusCode::OK,
        &CreateReportTemplateResponse {
            template: Some(Box::new(template)),
        },
    ))
}
pub async fn list(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (p, sort, dir) = options(q.as_deref())?;
    let b = business(&s, &u, CREATE).await?;
    let order = ScheduleOrder::new(&sort, &dir).map_err(|e| bad(&e))?;
    let result = s
        .store
        .schedules(b, p, order)
        .await
        .map_err(|_| failure("Failed to list scheduled reports"))?;
    Ok(json_response(StatusCode::OK, &result))
}
pub async fn create(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    save(&s, &u, None, req).await
}
pub async fn update(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    save(&s, &u, Some(&raw), req).await
}
async fn save(
    s: &Insights,
    u: &AuthUser,
    raw: Option<&str>,
    req: Request,
) -> Result<Response, Response> {
    let value: serde_json::Value = contract_body(req).await?;
    let active = value.get("is_active").and_then(|v| v.as_bool());
    let f: CreateScheduledReportRequest = serde_json::from_value::<Option<_>>(value)
        .map_err(|_| bad("invalid request body"))?
        .unwrap_or_default();
    let mut c = ContractChecks::default();
    let id = raw.map(|v| c.positive_path_id("id", v)).transpose()?;
    c.required("template_slug", &f.template_slug);
    c.required("frequency", &f.frequency);
    c.required("channel", &f.channel);
    c.required("recipient_email", &f.recipient_email);
    c.email("recipient_email", &f.recipient_email);
    c.finish()?;
    let b = business(
        s,
        u,
        if id.is_some() {
            "insights:reports:share"
        } else {
            CREATE
        },
    )
    .await?;
    if !matches!(f.frequency.as_str(), "daily" | "weekly" | "monthly") {
        return Err(bad(&format!("invalid cadence {:?}", f.frequency)));
    }
    if f.channel != "email" {
        return Err(bad(&format!("invalid channel {:?}", f.channel)));
    }
    let report = Some(Box::new(s.store.schedule(b, id, f, active).await.map_err(
        |e| match e {
            sqlx::Error::RowNotFound => bad("scheduled report not found"),
            _ => failure("Failed to save scheduled report"),
        },
    )?));
    Ok(if id.is_some() {
        json_response(StatusCode::OK, &UpdateScheduledReportResponse { report })
    } else {
        json_response(StatusCode::OK, &CreateScheduledReportResponse { report })
    })
}
pub async fn delete(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let b = business(&s, &u, CREATE).await?;
    s.store
        .delete_schedule(b, id)
        .await
        .map_err(|_| failure("Failed to delete scheduled report"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteScheduledReportResponse { deleted: true },
    ))
}
pub async fn generate(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let _: GenerateRevenueReportRequest = contract_body(req).await?;
    business(&s, &u, CREATE).await?;
    // This endpoint only returns a receipt; it creates no durable job.
    Ok(json_response(
        StatusCode::OK,
        &GenerateRevenueReportResponse {
            report_id: uuid::Uuid::new_v4().to_string(),
            url: String::new(),
            status: "queued".into(),
        },
    ))
}
pub async fn export(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, "insights:reports:export").await?;
    let date = |k| first_query_value(q.as_deref(), k).unwrap_or_default();
    let r = period(
        &format!("{},{}", date("from_date"), date("to_date")),
        today(&s, b).await?,
        false,
    )
    .ok_or_else(|| bad("Invalid date range"))?;
    let filename = format!("revenue_{}_{}.csv", r.start, r.end);
    let result = s
        .store
        .overview(b, r)
        .await
        .map_err(|e| unreadable("Failed to load revenue export", e))?;
    // A file cannot say that it is short of some sales, so there is none.
    if !result.missing_sources.is_empty() {
        return Err(failure("Failed to load revenue export"));
    }
    let mut csv = "date,amount_minor_units\n".to_string();
    let mut rows = Vec::new();
    for point in result.overview.unwrap_or_default().trend {
        let amount_minor_units = (point.amount * 100.).round() as i64;
        let _ = writeln!(csv, "{},{amount_minor_units}", point.date);
        rows.push(ExportRevenueRow {
            date: point.date,
            amount_minor_units,
        });
    }
    Ok(json_response(
        StatusCode::OK,
        &ExportRevenueReportResponse {
            filename,
            content_type: "text/csv".into(),
            csv,
            rows,
        },
    ))
}

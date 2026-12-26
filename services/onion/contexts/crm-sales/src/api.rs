use crate::application::Sales;
use axum::extract::Path;
use axum::{extract::State, http::StatusCode, response::Response, routing::get, Extension, Router};
use onion_platform::http::ContractChecks;
use onion_platform::{
    auth::AuthUser,
    authorization::APP_CRM,
    http::{json_response, onekit_error_response},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::GetLeadResponse;
use voxie_contracts::contracts::crm::sales::v1::types::{ListRepsResponse, Rep};
pub fn router(sales: Arc<Sales>) -> Router {
    Router::new()
        .route("/crm/sales/v1/activities", axum::routing::post(work::log))
        .route("/crm/sales/v1/tasks", get(work::list).post(work::create))
        .route("/crm/sales/v1/tasks/counts", get(work::counts))
        .route(
            "/crm/sales/v1/tasks/{id}",
            axum::routing::put(work::edit).delete(work::delete),
        )
        .route(
            "/crm/sales/v1/tasks/{id}/completion",
            axum::routing::put(work::complete),
        )
        .route("/crm/sales/v1/reps", get(reps))
        .route(
            "/crm/sales/v1/lead-imports",
            get(imports::list).post(imports::start),
        )
        .route(
            "/crm/sales/v1/lead-imports/{id}",
            axum::routing::put(imports::finish).delete(imports::undo),
        )
        .route(
            "/crm/sales/v1/lead-imports/{id}/rows",
            axum::routing::post(imports::rows),
        )
        .route("/crm/sales/v1/activity", get(work::activity))
        .route(
            "/crm/sales/v1/leads/{id}/conversion",
            axum::routing::put(deals::convert),
        )
        .route(
            "/crm/sales/v1/deals/{id}/stage",
            axum::routing::put(deals::move_stage),
        )
        .route(
            "/crm/sales/v1/deals/{id}/win",
            axum::routing::put(deals::win),
        )
        .route(
            "/crm/sales/v1/deals/{id}/lose",
            axum::routing::put(deals::lose),
        )
        .route(
            "/crm/sales/v1/deals/{id}/reopen",
            axum::routing::put(deals::reopen),
        )
        .route("/crm/sales/v1/deals", get(deals::list).post(deals::create))
        .route("/crm/sales/v1/deals/board", get(deals::board))
        .route("/crm/sales/v1/deals/stats", get(deals::stats))
        .route("/crm/sales/v1/stages/{id}/deals", get(deals::column))
        .route(
            "/crm/sales/v1/deals/{id}",
            get(deals::detail).put(deals::edit).delete(deals::delete),
        )
        .route(
            "/crm/sales/v1/contracts",
            get(contracts::list).post(contracts::create),
        )
        .route(
            "/crm/sales/v1/contracts/{id}",
            get(contracts::get).put(contracts::edit),
        )
        .route(
            "/crm/sales/v1/pipelines",
            get(pipelines::list).post(pipelines::create),
        )
        .route(
            "/crm/sales/v1/pipelines/{id}",
            axum::routing::put(pipelines::edit).delete(pipelines::delete),
        )
        .route(
            "/crm/sales/v1/leads/{id}/activities",
            get(timeline::<false>),
        )
        .route("/crm/sales/v1/deals/{id}/activities", get(timeline::<true>))
        .route(
            "/crm/sales/v1/activities/{id}",
            axum::routing::delete(delete_activity),
        )
        .route("/crm/sales/v1/leads/facets", get(facets))
        .route(
            "/crm/sales/v1/leads",
            get(search::<false>).post(create).put(bulk),
        )
        .route("/crm/sales/v1/leads/stats", get(search::<true>))
        .route(
            "/crm/sales/v1/leads/{id}",
            get(lead).put(edit).delete(remove),
        )
        .route(
            "/crm/sales/v1/leads/delete",
            axum::routing::post(remove_many),
        )
        .with_state(sales)
}
use crate::domain::SalesError;
use voxie_contracts::contracts::crm::sales::v1::types::{
    CreateLeadRequest, CreateLeadResponse, LeadFields, UpdateLeadBody, UpdateLeadResponse,
};
fn fields(body: Option<Box<LeadFields>>) -> Result<crate::domain::Lead, Response> {
    let f =
        body.ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "lead is required"))?;
    let value = f
        .value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            onion_platform::money::from_string(s).ok_or_else(|| {
                onekit_error_response(StatusCode::BAD_REQUEST, "value must be a decimal amount")
            })
        })
        .transpose()?;
    Ok(crate::domain::Lead {
        first: f.first_name,
        last: f.last_name,
        job_title: f.job_title,
        email: f.email,
        phone: f.phone,
        company: f.company_name,
        website: f.website,
        linkedin: f.linkedin,
        industry: f.industry,
        size: f.size,
        city: f.city,
        country: f.country,
        source: f.source,
        assigned: f.assigned_to,
        value,
        billing: f.billing,
        notes: f.notes,
        ..Default::default()
    })
}
async fn create(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    let body: CreateLeadRequest = onion_platform::http::contract_body(request).await?;
    let b = caller(&s, &u, "crm:customers:create").await?;
    let lead = s
        .save(b, u.user_id, None, fields(body.lead)?)
        .await
        .map_err(|e| fail(e, "create lead"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateLeadResponse {
            lead: Some(Box::new(lead)),
        },
    ))
}
async fn edit(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    let body: UpdateLeadBody = onion_platform::http::contract_body(request).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:edit").await?;
    let mut input = fields(body.lead)?;
    input.status = body.status;
    input.reason = body.disqualify_reason;
    let lead = s
        .save(b, u.user_id, Some(id), input)
        .await
        .map_err(|e| fail(e, "update lead"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateLeadResponse {
            lead: Some(Box::new(lead)),
        },
    ))
}
use voxie_contracts::contracts::crm::sales::v1::types::{
    DeleteLeadResponse, DeleteLeadsRequest, DeleteLeadsResponse,
};
async fn bulk(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::crm::sales::v1::types::{
        UpdateLeadsRequest, UpdateLeadsResponse,
    };
    let body: UpdateLeadsRequest = onion_platform::http::contract_body(request).await?;
    if body.ids.is_empty() {
        return Err(onion_platform::http::validation_error_response(vec![
            "ids must have at least 1 items".into(),
        ]));
    }
    let b = caller(&s, &u, "crm:customers:edit").await?;
    let updated = s
        .bulk(b, u.user_id, body)
        .await
        .map_err(|e| fail(e, "update leads"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateLeadsResponse { updated },
    ))
}
async fn timeline<const DEAL: bool>(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    axum::extract::RawQuery(q): axum::extract::RawQuery,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id(if DEAL { "deal_id" } else { "lead_id" }, &raw)?;
    let cursor =
        onion_platform::http::first_query_value(q.as_deref(), "cursor").unwrap_or_default();
    let limit = onion_platform::http::parse_query_i32(q.as_deref(), "limit")?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let page = s
        .repo
        .timeline(
            b,
            DEAL,
            id,
            cursor,
            if limit <= 0 { 50 } else { limit.min(200) },
        )
        .await
        .map_err(|e| {
            fail(
                e,
                if DEAL {
                    "list deal activities"
                } else {
                    "list lead activities"
                },
            )
        })?;
    Ok(json_response(StatusCode::OK, &page))
}
async fn delete_activity(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:delete").await?;
    s.repo
        .delete_activity(b, id)
        .await
        .map_err(|e| fail(e, "delete activity"))?;
    Ok(json_response(
        StatusCode::OK,
        &voxie_contracts::contracts::crm::sales::v1::types::DeleteActivityResponse {
            deleted: true,
        },
    ))
}
fn fail(e: SalesError, op: &str) -> Response {
    match e {
        SalesError::MissingImport => {
            onekit_error_response(StatusCode::NOT_FOUND, "Import not found")
        }
        SalesError::ImportClosed => {
            onekit_error_response(StatusCode::CONFLICT, "This import is no longer running")
        }
        SalesError::DealHasContract => {
            onekit_error_response(StatusCode::CONFLICT, "This deal has a contract")
        }
        SalesError::MissingContract => {
            onekit_error_response(StatusCode::NOT_FOUND, "Contract not found")
        }
        SalesError::MissingPipeline => {
            onekit_error_response(StatusCode::NOT_FOUND, "Pipeline not found")
        }
        SalesError::MissingStage => onekit_error_response(StatusCode::NOT_FOUND, "Stage not found"),
        SalesError::PipelineInUse => {
            onekit_error_response(StatusCode::CONFLICT, "This pipeline still has deals")
        }
        SalesError::StageInUse => {
            onekit_error_response(StatusCode::CONFLICT, "A removed stage still has deals")
        }
        SalesError::MissingTask => onekit_error_response(StatusCode::NOT_FOUND, "Task not found"),
        SalesError::MissingDeal => onekit_error_response(StatusCode::NOT_FOUND, "Deal not found"),
        SalesError::MissingActivity => {
            onekit_error_response(StatusCode::NOT_FOUND, "Activity not found")
        }
        SalesError::Immutable => onekit_error_response(
            StatusCode::CONFLICT,
            "System stage change activities cannot be deleted",
        ),
        SalesError::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Lead not found"),
        SalesError::Converted => onekit_error_response(
            StatusCode::CONFLICT,
            "This lead is converted; its work continues on its deal",
        ),
        SalesError::Busy => onekit_error_response(
            StatusCode::CONFLICT,
            "Its follow-ups are being changed, please try again",
        ),
        SalesError::Invalid(reason) => onekit_error_response(StatusCode::BAD_REQUEST, &reason),
        SalesError::Storage => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to {op}"),
        ),
    }
}
mod contracts;
mod deals;
mod imports;
mod pipelines;
mod work;
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
async fn search<const STATS: bool>(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Response, Response> {
    use onion_platform::http::{first_query_value, parse_query_i32, parse_query_i64};
    use voxie_contracts::contracts::crm::sales::v1::types::ListLeadsRequest;
    let q = raw.as_deref();
    let get = |key: &str| first_query_value(q, key).unwrap_or_default();
    let integer = |key: &str| {
        first_query_value(q, key)
            .map(|_| parse_query_i32(q, key))
            .transpose()
    };
    let f = ListLeadsRequest {
        statuses: if STATS {
            String::new()
        } else {
            get("statuses")
        },
        reps: get("reps"),
        sources: get("sources"),
        industries: get("industries"),
        sizes: get("sizes"),
        countries: get("countries"),
        cities: get("cities"),
        billing: get("billing"),
        import_id: first_query_value(q, "import_id")
            .map(|_| parse_query_i64(q, "import_id"))
            .transpose()?,
        follow_up: get("follow_up"),
        has_phone: get("has_phone"),
        has_email: get("has_email"),
        has_website: get("has_website"),
        has_linkedin: get("has_linkedin"),
        has_company: get("has_company"),
        has_value: get("has_value"),
        contacted: get("contacted"),
        attempts_min: integer("attempts_min")?,
        attempts_max: integer("attempts_max")?,
        value_min: get("value_min"),
        value_max: get("value_max"),
        created_from: get("created_from"),
        created_to: get("created_to"),
        active_from: get("active_from"),
        active_to: get("active_to"),
        search: get("search"),
        sort: if STATS { String::new() } else { get("sort") },
        cursor: get("cursor"),
        limit: if STATS {
            0
        } else {
            parse_query_i32(q, "limit")?
        },
        today: get("today"),
        utc_offset_minutes: parse_query_i32(q, "utc_offset_minutes")?,
    };
    let b = caller(&s, &u, "crm:customers:view").await?;
    let op = if STATS {
        "load lead stats"
    } else {
        "list leads"
    };
    let filter = crate::domain::search::Filter::parse(f).map_err(|e| fail(e, op))?;
    if STATS {
        let result = s.repo.stats(b, filter).await.map_err(|e| fail(e, op))?;
        Ok(json_response(StatusCode::OK, &result))
    } else {
        let result = s.repo.leads(b, filter).await.map_err(|e| fail(e, op))?;
        Ok(json_response(StatusCode::OK, &result))
    }
}
async fn remove(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:delete").await?;
    s.remove(b, &[id], true)
        .await
        .map_err(|e| fail(e, "delete lead"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteLeadResponse { deleted: true },
    ))
}
async fn remove_many(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    let body: DeleteLeadsRequest = onion_platform::http::contract_body(request).await?;
    if body.ids.is_empty() {
        return Err(onion_platform::http::validation_error_response(vec![
            "ids must have at least 1 items".into(),
        ]));
    }
    let b = caller(&s, &u, "crm:customers:delete").await?;
    let deleted = s
        .remove(b, &body.ids, false)
        .await
        .map_err(|e| fail(e, "delete leads"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeleteLeadsResponse { deleted },
    ))
}
async fn caller(s: &Sales, u: &AuthUser, permission: &str) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, permission) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
async fn lead(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let value = s
        .repo
        .lead(b, id)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get lead")
        })?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Lead not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetLeadResponse {
            lead: Some(Box::new(value)),
        },
    ))
}
async fn facets(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
    let facets = s.repo.facets(b).await.map_err(|_| {
        onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list lead facets",
        )
    })?;
    Ok(json_response(StatusCode::OK, &facets))
}
async fn reps(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
    let reps = s
        .repo
        .reps(b)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list reps")
        })?
        .into_iter()
        .map(|(id, name)| Rep { id, name })
        .collect();
    Ok(json_response(StatusCode::OK, &ListRepsResponse { reps }))
}

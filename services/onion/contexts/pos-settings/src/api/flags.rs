use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{contract_body, json_response};
use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use serde_json::{json, Value};
use voxie_contracts::contracts::hub::business::v1::types::{
    RegisterFlagLimits, SetRegisterReviewersRequest,
};

use super::register_types::{dash_author, dash_business, failure};
use crate::application::{PosSettingsService, ReviewerDirectory};
use crate::domain::{FlagLimits, Reviewer, SettingsError};

const MAX_OPTIONS: usize = 500;

pub(super) fn router(directory: Arc<dyn ReviewerDirectory>) -> Router<Arc<PosSettingsService>> {
    Router::new()
        .route(
            "/hub/business/v1/register-reviewers",
            get(read_reviewers)
                .put(save_reviewers)
                .layer(Extension(directory)),
        )
        .route(
            "/hub/business/v1/register-flag-limits",
            get(read_limits).put(save_limits),
        )
}

/// Chosen people who can no longer approve are left out, so they do not block the next save.
fn reviewers(ids: &[i64], approvers: &[Reviewer]) -> Response {
    let chosen: Vec<String> = approvers
        .iter()
        .filter(|person| ids.contains(&person.user_id))
        .map(|person| person.user_id.to_string())
        .collect();
    let options: Vec<Value> = approvers
        .iter()
        .take(MAX_OPTIONS)
        .map(|person| json!({"user_id": person.user_id.to_string(), "name": person.name}))
        .collect();
    // The generated serializer drops empty vectors, but [] says that nobody is chosen.
    json_response(
        StatusCode::OK,
        &json!({"reviewer_ids": chosen, "options": options}),
    )
}

async fn approvers(
    directory: &dyn ReviewerDirectory,
    business: i64,
) -> Result<Vec<Reviewer>, Response> {
    directory
        .approvers(business)
        .await
        .map_err(|error| failure(SettingsError::Other(error)))
}

async fn read_reviewers(
    State(service): State<Arc<PosSettingsService>>,
    Extension(directory): Extension<Arc<dyn ReviewerDirectory>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, false)?;
    let ids = service
        .register_reviewers(business)
        .await
        .map_err(failure)?;
    Ok(reviewers(
        &ids,
        &approvers(directory.as_ref(), business).await?,
    ))
}

async fn save_reviewers(
    State(service): State<Arc<PosSettingsService>>,
    Extension(directory): Extension<Arc<dyn ReviewerDirectory>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, true)?;
    let invalid = || failure(SettingsError::InvalidReviewers);
    // The generated decoder defaults a missing list to [], which would clear the choice.
    let body = contract_body::<Value>(request).await?;
    if !body["reviewer_ids"].is_array() {
        return Err(invalid());
    }
    let SetRegisterReviewersRequest { reviewer_ids } =
        serde_json::from_value(body).map_err(|_| invalid())?;
    let approvers = approvers(directory.as_ref(), business).await?;
    let saved = service
        .save_register_reviewers(business, dash_author(&user), reviewer_ids, &approvers)
        .await
        .map_err(failure)?;
    Ok(reviewers(&saved, &approvers))
}

fn limits(limits: &FlagLimits, currency: String) -> Response {
    json_response(
        StatusCode::OK,
        &RegisterFlagLimits {
            voids_per_shift: limits.voids_per_shift,
            short_close: limits
                .short_close
                .map(|amount| amount.format(minor_units(&currency))),
            currency,
            edits_after_close: Some(limits.edits_after_close),
        },
    )
}

async fn read_limits(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, false)?;
    let (current, currency) = service.flag_limits(business).await.map_err(failure)?;
    Ok(limits(&current, currency))
}

async fn save_limits(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, true)?;
    let invalid = || failure(SettingsError::InvalidFlagLimits);
    let body = contract_body::<Value>(request).await?;
    if !body.is_object() {
        return Err(invalid());
    }
    let input: RegisterFlagLimits = serde_json::from_value(body).map_err(|_| invalid())?;
    input.validate().map_err(|_| invalid())?;
    let units = minor_units(&input.currency);
    let short_close = input
        .short_close
        .as_deref()
        .map(CurrencyAmount::parse)
        .transpose()
        .ok()
        // Refuse decimals the currency does not have rather than hide them on the next read.
        .filter(|amount| amount.is_none_or(|amount| amount.fits(units)))
        .ok_or_else(invalid)?;
    let next = FlagLimits {
        voids_per_shift: input.voids_per_shift,
        short_close,
        edits_after_close: input.edits_after_close.ok_or_else(invalid)?,
    };
    service
        .save_flag_limits(business, dash_author(&user), &next, &input.currency)
        .await
        .map_err(failure)?;
    Ok(limits(&next, input.currency.trim().to_ascii_uppercase()))
}

#[cfg(test)]
mod tests;

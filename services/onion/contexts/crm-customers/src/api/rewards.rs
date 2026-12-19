use super::{
    bad, caller, contract_body, failed, first_query_value, json_response, onekit_error_response,
    parse_query_i32, Arc, AuthUser, Customers, Extension, RawQuery, Request, Response, State,
    StatusCode,
};
use crate::domain::{Member, Reward};

pub async fn members(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    #[derive(serde::Serialize)]
    struct Members {
        members: Vec<Member>,
    }
    let limit = parse_query_i32(raw.as_deref(), "limit")?;
    let offset = parse_query_i32(raw.as_deref(), "offset")?.max(0);
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    let members = s
        .repo
        .members(
            b,
            if (1..=200).contains(&limit) {
                limit
            } else {
                50
            },
            offset,
        )
        .await
        .map_err(|_| failed("Failed to list loyalty members"))?;
    Ok(json_response(StatusCode::OK, &Members { members }))
}
pub async fn list(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    #[derive(serde::Serialize)]
    struct Rewards {
        rewards: Vec<Reward>,
    }
    let active = matches!(
        first_query_value(raw.as_deref(), "active_only").as_deref(),
        Some("1" | "true" | "True" | "TRUE" | "t" | "T")
    );
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    let rewards = s
        .repo
        .rewards(b, active)
        .await
        .map_err(|_| failed("Failed to list loyalty rewards"))?;
    Ok(json_response(StatusCode::OK, &Rewards { rewards }))
}
pub async fn save(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(serde::Serialize)]
    struct Saved {
        id: i64,
        message: &'static str,
    }
    let mut f: Reward = contract_body(request).await?;
    if f.name.is_empty() {
        return Err(bad("Reward name is required"));
    }
    if f.points_cost < 0 {
        return Err(bad("Points cost cannot be negative"));
    }
    if f.stock.is_some_and(|n| n < 0) {
        return Err(bad("Stock cannot be negative"));
    }
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    if f.category.is_empty() {
        f.category = "general".into()
    }
    let message = if f.id == 0 {
        "Reward created"
    } else {
        "Reward updated"
    };
    let id = s
        .repo
        .save_reward(b, u.user_id, f)
        .await
        .map_err(|_| failed("Failed to save reward"))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Reward not found"))?;
    s.backplane
        .invalidate(&[format!("cache:loyalty:{b}:*")])
        .await;
    Ok(json_response(StatusCode::OK, &Saved { id, message }))
}

//! Lets a manager look back at Register entries at the till. An entry already
//! counts when it is recorded. Finance decides on an expense by the same rules
//! as its own screen. Any other entry is decided on here: a confirm only marks
//! it, and a rejection takes its money back the way it came.

use super::{
    application::{approves_at, legacy_access},
    domain::review::{rejectable, reviewed, wanted},
    infrastructure::review::{self as store, Refusal, Waiting},
    *,
};
use axum::{
    extract::RawQuery,
    http::HeaderMap,
    routing::{get, post},
};
use onion_finance_expenses::{
    application::Expenses,
    domain::review::{normalize, Failure as Finance},
};
use onion_platform::http::{first_query_value, parse_query_i64};
use onion_pos_orders::application::resume::Actor;
use sqlx::MySqlPool;
use voxie_contracts::contracts::{
    finance::expenses::v1::types::ReviewRegisterExpenseBody,
    pos::register_review::v1::types::{
        DecideRegisterReviewRequest, DecideRegisterReviewResponse, ListRegisterReviewsResponse,
        RegisterReview,
    },
};

const APPROVE: &str = "pos:cash:approve";

pub struct Reviews {
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub files: onion_cdn::file_links::FileLinks,
    pub pool: MySqlPool,
    pub expenses: Arc<Expenses>,
}

pub fn router(service: Reviews) -> Router {
    Router::new()
        .route("/pos/register-review/v1/entries", get(list))
        .route("/pos/register-review/v1/decisions", post(decide))
        .with_state(Arc::new(service))
}

fn denied() -> Response {
    ApiError::permission_denied().into_response()
}

fn failed(what: &'static str, error: impl std::fmt::Display) -> Response {
    eprintln!("register review: {what}: {error}");
    ApiError::internal(what).into_response()
}

fn conflict(code: &str, message: &str) -> Response {
    refusal(StatusCode::CONFLICT, code, message)
}

fn refusal(status: StatusCode, code: &str, message: &str) -> Response {
    json_response(status, &serde_json::json!({"code":code,"message":message}))
}

/// Whether the manager recorded the entry. Without a PIN it carries the till's
/// own account, so whoever that account belongs to counts as well.
fn own(entry: &CashMovement, manager: &Actor) -> bool {
    entry.employee_id == manager.employee
        || entry.pos_user_id.is_some() && entry.pos_user_id == manager.roster
}

/// Whether only an owner or admin may reject the entry: a cash in, drop or swap
/// without a PIN.
fn needs_admin(entry: &CashMovement) -> bool {
    entry.pos_user_id.is_none() && entry.r#type != "expense"
}

/// Who decides, and whether they are an owner or admin of the business.
struct Manager {
    business: i64,
    actor: Actor,
    admin: bool,
}

impl Reviews {
    /// The manager behind the PIN, who may approve cash at the location now.
    /// The till's own account never stands in for one.
    async fn manager(
        &self,
        device: &AuthUser,
        location: i64,
        token: &str,
    ) -> Result<Manager, Response> {
        let business = self
            .tenant
            .resolve_business_id(device.business_id, device.user_id)
            .await
            .map_err(|_| denied())?;
        let token = token.trim();
        if token.is_empty() || token.len() > 4096 {
            return Err(ApiError::bad_request("A PIN sign-in is required").into_response());
        }
        let (actor, manager) = onion_pos_orders::api::till_identity(
            &self.orders,
            &self.gate,
            device,
            business,
            location,
            token,
        )
        .await?;
        if actor.roster.is_none()
            || actor.employee != manager.user_id
            || manager.business_id != business
            || legacy_access(&manager, location, &[APPROVE]).is_none()
        {
            return Err(denied());
        }
        match approves_at(&self.pool, &manager, location).await {
            Ok(true) => Ok(Manager {
                business,
                actor,
                admin: manager.is_business_admin(),
            }),
            Ok(false) => Err(refusal(
                StatusCode::FORBIDDEN,
                "location_not_assigned",
                "Ask an owner to assign you to this location in Team",
            )),
            Err(error) => {
                eprintln!("could not read the manager's locations: {error}");
                Err(ApiError::internal("Your locations could not be checked").into_response())
            }
        }
    }

    async fn shown(&self, waiting: Waiting, manager: &Manager) -> RegisterReview {
        let (mut entry, mut swap_in) = (waiting.entry, waiting.swap_in);
        for shown in std::iter::once(&mut entry).chain(&mut swap_in) {
            if let Some(raw) = shown.attachment_url.take() {
                shown.attachment_url = self
                    .files
                    .delivery(&self.pool, shown.business_id, &raw)
                    .await;
            }
        }
        RegisterReview {
            review_version: waiting.version,
            employee_name: waiting.employee,
            category_name: waiting.category,
            customer_name: waiting.customer,
            can_reject: rejectable(&entry.r#type) && (manager.admin || !needs_admin(&entry)),
            own: own(&entry, &manager.actor),
            without_pin: entry.pos_user_id.is_none(),
            needs_rate: waiting.needs_rate,
            has_goods: waiting.has_goods,
            entry: Some(Box::new(entry)),
            swap_in: swap_in.map(Box::new),
        }
    }
}

async fn list(
    State(s): State<Arc<Reviews>>,
    Extension(device): Extension<AuthUser>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let raw = raw.as_deref();
    let location = parse_query_i64(raw, "location_id")?;
    let mut checks = ContractChecks::default();
    checks.required_positive(
        "location_id",
        first_query_value(raw, "location_id").map(|_| location),
    );
    checks.finish()?;
    let after = parse_query_i64(raw, "cursor")?.max(0);
    let types = wanted(&first_query_value(raw, "types").unwrap_or_default());
    let token = headers
        .get(onion_platform::posoperator::HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let manager = s.manager(&device, location, token).await?;
    let business = manager.business;
    let unread = |error| failed("Failed to list the entries to review", error);
    let (page, more) = store::waiting(&s.pool, business, location, &types, after)
        .await
        .map_err(unread)?;
    let waiting = store::waiting_for(
        &s.pool,
        business,
        location,
        &types,
        manager.actor.employee,
        manager.actor.roster,
    )
    .await
    .map_err(unread)?;
    let next_cursor = page.last().filter(|_| more).map(|last| last.entry.id);
    let mut reviews = Vec::with_capacity(page.len());
    for entry in page {
        reviews.push(s.shown(entry, &manager).await);
    }
    Ok(json_response(
        StatusCode::OK,
        &ListRegisterReviewsResponse {
            reviews,
            next_cursor,
            waiting: waiting.try_into().unwrap_or(i32::MAX),
        },
    ))
}

fn validate(r: &DecideRegisterReviewRequest) -> Result<(), Response> {
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", r.location_id);
    checks.required_positive("entry_id", r.entry_id);
    checks.required("action", domain::text(&r.action));
    checks.length("reason", r.reason.as_deref(), 0, 255);
    if domain::text(&r.action) == "reject" {
        checks.required("reason", domain::text(&r.reason));
    }
    checks.range("review_version", r.review_version, 0, i32::MAX);
    checks.required("operator_token", domain::text(&r.operator_token));
    checks.length("operator_token", r.operator_token.as_deref(), 1, 4096);
    checks.finish()?;
    if !matches!(domain::text(&r.action), "confirm" | "reject") {
        return Err(ApiError::bad_request("action must be confirm or reject").into_response());
    }
    if r.review_version.is_none() {
        return Err(ApiError::bad_request("The review version is required").into_response());
    }
    Ok(())
}

fn refused(reason: Finance) -> Response {
    match reason {
        Finance::Rejected | Finance::Settled | Finance::WrittenOff | Finance::Stale => conflict(
            "register_review_decided",
            "Someone else decided on this entry in the meantime",
        ),
        Finance::Voided => conflict(
            "register_entry_undone",
            "The cashier undid this entry, so there is nothing left to review",
        ),
        Finance::Unvalued => conflict(
            "register_review_needs_rate",
            "This entry has no exchange rate yet. Confirm it in Finance, which asks for the rate",
        ),
        Finance::Invalid(message) => ApiError::bad_request(message).into_response(),
        other => failed("Failed to review the entry", format!("{other:?}")),
    }
}

fn not_reviewed() -> Response {
    conflict(
        "register_entry_not_reviewable",
        "Entries of this type are not reviewed here",
    )
}

fn unmarked(reason: Refusal) -> Response {
    match reason {
        Refusal::Missing => ApiError::not_found("Register entry not found").into_response(),
        Refusal::Undone => refused(Finance::Voided),
        Refusal::Decided => refused(Finance::Stale),
        Refusal::NotReviewed => not_reviewed(),
        Refusal::Storage(error) => failed("Failed to review the entry", error),
    }
}

async fn decide(
    State(s): State<Arc<Reviews>>,
    Extension(device): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: DecideRegisterReviewRequest = contract_body(request).await?;
    validate(&r)?;
    let location = r.location_id.unwrap_or_default();
    let Manager {
        business,
        actor: manager,
        admin,
    } = s
        .manager(&device, location, domain::text(&r.operator_token))
        .await?;
    let unread = |error| failed("Failed to review the entry", error);
    // An entry of another location reads the same as one that is not there.
    let entry = store::entry(&s.pool, business, location, r.entry_id.unwrap_or_default())
        .await
        .map_err(unread)?
        // A swap is decided on through the money that went out.
        .filter(|entry| entry.r#type != "swap_in")
        .ok_or_else(|| ApiError::not_found("Register entry not found").into_response())?;
    if own(&entry, &manager) {
        return Err(refusal(
            StatusCode::FORBIDDEN,
            "register_entry_own",
            "Someone else has to review an entry you recorded",
        ));
    }
    if !reviewed(&entry.r#type) {
        return Err(not_reviewed());
    }
    let reject = domain::text(&r.action) == "reject";
    if reject && !rejectable(&entry.r#type) {
        return Err(conflict(
            "register_entry_confirm_only",
            "An entry of this type can only be confirmed",
        ));
    }
    if reject && !admin && needs_admin(&entry) {
        return Err(refusal(
            StatusCode::FORBIDDEN,
            "register_reject_needs_admin",
            "An owner or admin has to reject an entry recorded without a PIN",
        ));
    }
    let seen = r.review_version.unwrap_or_default();
    // Every decision raises the version, so only an undecided entry is at 0.
    // Changing the decision on an expense is Finance's to do.
    if entry.r#type == "expense" && seen != 0 {
        return Err(refused(Finance::Stale));
    }
    let body = normalize(ReviewRegisterExpenseBody {
        action: domain::text(&r.action).into(),
        reason: r.reason.clone(),
        review_version: r.review_version,
        ..Default::default()
    })
    .map_err(refused)?;
    let reason = body.reason.clone();
    let name = s
        .expenses
        .names
        .business_user_name(business, manager.employee)
        .await
        .unwrap_or_default();
    if entry.r#type != "expense" {
        let (review_status, review_version) = store::decide(
            &s.pool,
            &entry,
            &store::Decision {
                reject,
                seen,
                reason: reason.as_deref(),
                manager: manager.employee,
                roster: manager.roster,
                name: &name,
                device: device.user_id,
            },
        )
        .await
        .map_err(unmarked)?;
        s.orders
            .backplane
            .invalidate(&[format!("cache:pos_cash_movements:{business}:*")])
            .await;
        return Ok(json_response(
            StatusCode::OK,
            &DecideRegisterReviewResponse {
                entry_id: entry.id,
                review_status,
                review_version,
            },
        ));
    }
    let expense = store::expense_of(&s.pool, &entry)
        .await
        .map_err(unread)?
        .ok_or_else(|| refused(Finance::Voided))?;
    let decided = if reject { "rejected" } else { "approved" };
    let result = s
        .expenses
        .store
        .review(business, expense, manager.employee, &name, body)
        .await;
    s.expenses.invalidate(business).await;
    // Brings the decision to the till's own entry and its History line. Finance
    // has it either way, and any later read tries again.
    let _ = s.expenses.read(business, expense, false).await;
    let (status, version, by, why) = store::decision(&s.pool, business, expense)
        .await
        .map_err(unread)?;
    if let Err(reason_refused) = result {
        // The answer to the first try may have been lost on its way.
        let mine = status.as_deref() == Some(decided)
            && by == Some(manager.employee)
            && why == reason
            && r.review_version.and_then(|seen| seen.checked_add(1)) == Some(version);
        if !mine {
            return Err(refused(reason_refused));
        }
    }
    Ok(json_response(
        StatusCode::OK,
        &DecideRegisterReviewResponse {
            entry_id: entry.id,
            review_status: status.unwrap_or_default(),
            review_version: version,
        },
    ))
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;

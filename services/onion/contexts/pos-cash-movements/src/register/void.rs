use super::{
    infrastructure::void::{undo, Refusal, Target, Undo},
    *,
};
use voxie_contracts::contracts::pos::cash::v1::types::{
    VoidRegisterEntryRequest, VoidRegisterEntryResponse,
};

fn validate(r: &VoidRegisterEntryRequest) -> Result<(), Response> {
    let mut checks = ContractChecks::default();
    if r.void_key.is_none() {
        checks.required("void_key", "")
    }
    checks.length("void_key", r.void_key.as_deref(), 8, 64);
    checks.length("client_entry_id", r.client_entry_id.as_deref(), 0, 64);
    checks.length("swap_key", r.swap_key.as_deref(), 0, 64);
    checks.required_positive("branch_id", r.branch_id);
    checks.required_positive("session_id", r.session_id);
    checks.required("reason", domain::text(&r.reason));
    checks.length("reason", r.reason.as_deref(), 1, 255);
    checks.length("note", r.note.as_deref(), 0, 1000);
    // Without a PIN there is no telling whose entry it is on a shared till.
    checks.required("operator_token", domain::text(&r.operator_token));
    checks.length("operator_token", r.operator_token.as_deref(), 1, 4096);
    checks.finish()
}

fn refused(refusal: Refusal) -> Response {
    let (status, code, message) = match refusal {
        Refusal::Missing => return ApiError::not_found("Register entry not found").into_response(),
        Refusal::KeyUsed => {
            return ApiError::bad_request("This void_key belongs to another entry").into_response()
        }
        Refusal::Storage(error) => {
            eprintln!("register undo failed: {error}");
            return ApiError::internal("Failed to undo the register entry").into_response();
        }
        Refusal::NotYours => (
            StatusCode::FORBIDDEN,
            "register_entry_not_yours",
            "Only the employee who recorded this entry can undo it",
        ),
        Refusal::Undone => (
            StatusCode::CONFLICT,
            "register_entry_undone",
            "This entry was already undone",
        ),
        Refusal::Closed => (
            StatusCode::CONFLICT,
            "register_closed",
            "The register has closed, so a manager has to correct this entry",
        ),
        Refusal::Manager => (
            StatusCode::CONFLICT,
            "register_entry_needs_manager",
            "Only a manager can correct this entry",
        ),
        Refusal::Rejected => (
            StatusCode::CONFLICT,
            "register_entry_reviewed",
            "A manager already decided on this entry",
        ),
    };
    json_response(status, &serde_json::json!({"code":code,"message":message}))
}

/// Undoes the caller's own entry while its register is open.
pub(super) async fn create(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: VoidRegisterEntryRequest = contract_body(request).await?;
    validate(&r)?;
    let bad = |msg: &str| ApiError::bad_request(msg).into_response();
    let key = domain::text(&r.void_key);
    if key.len() < 8 {
        return Err(bad("void_key must be at least 8 characters"));
    }
    let target = match (domain::text(&r.client_entry_id), domain::text(&r.swap_key)) {
        (entry, "") if !entry.is_empty() => Target::Entry(entry.into()),
        ("", swap) if !swap.is_empty() => Target::Swap(swap.into()),
        _ => return Err(bad("Send either client_entry_id or swap_key")),
    };
    let business = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    let occurred = domain::occurred(domain::text(&r.occurred_at)).map_err(bad)?;
    if occurred.is_some_and(|at| at > chrono::Utc::now() + chrono::Duration::minutes(10)) {
        return Err(bad("occurred_at must be when the entry was undone"));
    }
    let branch = r.branch_id.unwrap_or_default();
    let change = Change {
        business,
        user: &u,
        id: 0,
        edit: (),
        gate: &s.gate,
        token: domain::text(&r.operator_token),
    };
    let actor = onion_pos_orders::api::register_actor(&s.orders, change, branch, occurred).await?;
    let note = domain::text(&r.note);
    let (mut entries, duplicate) = undo(
        &s.ledger.0,
        &Undo {
            business,
            branch,
            session: r.session_id.unwrap_or_default(),
            device: u.user_id,
            employee: actor.employee,
            roster: actor.roster,
            key: key.into(),
            target,
            reason: domain::text(&r.reason).into(),
            note: (!note.is_empty()).then(|| note.into()),
            occurred,
        },
    )
    .await
    .map_err(refused)?;
    s.orders
        .backplane
        .invalidate(&[
            format!("cache:pos_cash_movements:{business}:*"),
            format!("cache:expenses:{business}:*"),
        ])
        .await;
    for entry in &mut entries {
        s.sign(entry).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &VoidRegisterEntryResponse { entries, duplicate },
    ))
}

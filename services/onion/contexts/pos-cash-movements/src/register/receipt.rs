use super::*;
use voxie_contracts::contracts::pos::cash::v1::types::{
    AttachRegisterReceiptRequest, AttachRegisterReceiptResponse,
};
fn failed() -> Response {
    ApiError::internal("Failed to attach the receipt photo").into_response()
}
fn missing() -> Response {
    ApiError::not_found("Register entry not found").into_response()
}
impl Register {
    pub(super) async fn check_photo(&self, b: i64, raw: &str) -> Result<String, Response> {
        self.files
            .owned(&self.ledger.0, b, raw)
            .await
            .map_err(|_| ApiError::internal("Failed to check the receipt photo").into_response())?
            .ok_or_else(|| {
                ApiError::bad_request("The receipt photo must be uploaded by this business")
                    .into_response()
            })
    }
    pub(super) async fn sign(&self, e: &mut CashMovement) {
        if let Some(raw) = e.attachment_url.take() {
            e.attachment_url = self
                .files
                .delivery(&self.ledger.0, e.business_id, &raw)
                .await
        }
    }
    pub(super) async fn attach(
        &self,
        e: &mut CashMovement,
        link: String,
        employee: i64,
        roster: Option<i64>,
        device: i64,
        retry: bool,
    ) -> Result<(), Response> {
        let pool = &self.ledger.0;
        let updated=sqlx::query("UPDATE pos_cash_movements SET attachment_url=? WHERE business_id=? AND id=? AND branch_id=? AND client_entry_id IS NOT NULL AND (attachment_url IS NULL OR attachment_url='')")
            .bind(&link).bind(e.business_id).bind(e.id).bind(e.branch_id).execute(pool).await.map_err(|_|failed())?;
        if updated.rows_affected() == 0 {
            let stored=sqlx::query_scalar::<_,Option<String>>("SELECT attachment_url FROM pos_cash_movements WHERE business_id=? AND branch_id=? AND id=? AND client_entry_id IS NOT NULL")
                .bind(e.business_id).bind(e.branch_id).bind(e.id).fetch_optional(pool).await.map_err(|_|failed())?.ok_or_else(missing)?;
            if stored.as_ref() != Some(&link) {
                if retry {
                    e.attachment_url = stored;
                    return Ok(());
                }
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "This entry already has a receipt photo",
                )
                .into_response());
            }
        } else {
            self.orders
                .backplane
                .invalidate(&[format!("cache:pos_cash_movements:{}:*", e.business_id)])
                .await;
        }
        e.attachment_url = Some(link);
        if e.r#type == "expense" {
            let mut conn = pool.acquire().await.map_err(|_| failed())?;
            posting::expense(&mut conn, e).await.map_err(|_| failed())?;
        }
        if e.r#type == delivery::KIND {
            let mut conn = pool.acquire().await.map_err(|_| failed())?;
            let photo = e.attachment_url.as_deref().unwrap_or_default();
            onion_finance_bills::till::attach_from_register(&mut conn, e.business_id, e.id, photo)
                .await
                .map_err(|_| failed())?;
        }
        if retry && updated.rows_affected() == 0 {
            let owed=sqlx::query("SELECT id FROM pos_audit_log WHERE business_id=? AND history_key=? AND JSON_EXTRACT(after_state,'$.attachment_url') IS NULL")
                .bind(e.business_id).bind(format!("register.entry.recorded:{}",e.id)).fetch_optional(pool).await.map_err(|_|failed())?;
            if owed.is_none() {
                return Ok(());
            }
        }
        let mut audit = e.clone();
        audit.employee_id = employee;
        audit.pos_user_id = roster;
        audit.recorded_by_user_id = Some(device);
        history::receipt(pool, &audit).await.map_err(|_| {
            ApiError::internal("Failed to record the entry in History").into_response()
        })
    }
}
pub(super) async fn attach(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: AttachRegisterReceiptRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("id", r.id);
    checks.required_positive("branch_id", r.branch_id);
    if r.attachment_url.is_none() {
        checks.required("attachment_url", "")
    }
    checks.length("attachment_url", r.attachment_url.as_deref(), 1, 1024);
    checks.length("operator_token", r.operator_token.as_deref(), 0, 4096);
    checks.finish()?;
    let business = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    let location = r.branch_id.unwrap_or_default();
    let change = Change {
        business,
        user: &u,
        id: 0,
        edit: (),
        gate: &s.gate,
        token: domain::text(&r.operator_token),
    };
    let actor = onion_pos_orders::api::register_actor(&s.orders, change, location, None).await?;
    let link = s
        .check_photo(business, domain::text(&r.attachment_url))
        .await?;
    let mut conn = s.ledger.0.acquire().await.map_err(|_| failed())?;
    let key=sqlx::query_scalar::<_,String>("SELECT client_entry_id FROM pos_cash_movements WHERE business_id=? AND branch_id=? AND id=? AND client_entry_id IS NOT NULL")
        .bind(business).bind(location).bind(r.id).fetch_optional(&mut *conn).await.map_err(|_|failed())?.ok_or_else(missing)?;
    let mut entry = infrastructure::existing(&mut conn, business, location, &key)
        .await
        .map_err(|_| failed())?
        .ok_or_else(missing)?;
    drop(conn);
    s.attach(
        &mut entry,
        link,
        actor.employee,
        actor.roster,
        u.user_id,
        false,
    )
    .await?;
    s.sign(&mut entry).await;
    Ok(json_response(
        StatusCode::OK,
        &AttachRegisterReceiptResponse {
            entry: Some(Box::new(entry)),
        },
    ))
}

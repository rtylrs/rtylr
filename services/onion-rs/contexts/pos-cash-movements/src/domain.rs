use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct CashMovement {
    pub id: i64,
    pub business_id: i64,
    pub branch_id: i64,
    pub terminal_id: Option<i64>,
    pub session_id: i64,
    pub employee_id: i64,
    pub movement_type: String,
    pub amount_cents: i64,
    pub reason: Option<String>,
    pub approved_by: Option<i64>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateCashMovementInput {
    pub business_id: i64,
    pub branch_id: i64,
    pub terminal_id: Option<i64>,
    pub session_id: i64,
    pub employee_id: i64,
    pub movement_type: String,
    pub amount: f64,
    pub reason: Option<String>,
    pub approved_by: Option<i64>,
}

pub fn validate_create_input(input: &CreateCashMovementInput) -> Result<(), String> {
    if input.business_id == 0 {
        return Err("business id is required".to_string());
    }
    if input.branch_id == 0 {
        return Err("branch id is required".to_string());
    }
    if input.session_id == 0 {
        return Err("session id is required".to_string());
    }
    if input.employee_id == 0 {
        return Err("employee id is required".to_string());
    }
    if input.amount <= 0.0 {
        return Err("amount must be positive".to_string());
    }
    if !matches!(
        input.movement_type.as_str(),
        "drop" | "pickup" | "adjustment" | "cash_in" | "cash_out"
    ) {
        return Err(format!(
            "invalid cash movement type {:?}",
            input.movement_type
        ));
    }
    Ok(())
}

use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct BillingSummary {
    pub plan: String,
    pub status: String,
    pub current_usage: f64,
    pub usage_limit: f64,
    pub next_billing_date: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Invoice {
    pub id: i64,
    pub amount: f64,
    pub currency: String,
    pub status: String,
    pub issued_at: Option<NaiveDateTime>,
    pub paid_at: Option<NaiveDateTime>,
}

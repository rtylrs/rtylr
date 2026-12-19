use crate::reconciliation::*;
use serde::Serialize;
#[derive(Serialize)]
pub struct Transaction {
    pub id: i64,
    pub owner_id: i64,
    pub bank_account_id: i64,
    pub amount_minor_units: i64,
    pub currency: String,
    pub occurred_at: String,
    pub description: String,
    pub external_id: String,
    pub matched_expense_id: Option<i64>,
    pub matched_invoice_id: Option<i64>,
    pub created_at: String,
}
impl Transaction {
    pub fn redact(&mut self) {
        self.bank_account_id = 0;
        self.external_id.clear();
        self.matched_expense_id = None;
        self.matched_invoice_id = None;
    }
}
#[derive(Serialize)]
pub struct Page {
    pub transactions: Vec<Transaction>,
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
}
#[derive(Serialize)]
pub struct Imported {
    pub imported: i64,
}
#[derive(Debug)]
pub enum MatchError {
    Feed,
    Target,
    Conflict,
    Storage,
}
impl From<sqlx::Error> for MatchError {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|db| db.is_unique_violation())
        {
            Self::Conflict
        } else {
            Self::Storage
        }
    }
}
pub struct Target {
    pub id: i64,
    pub kind: &'static str,
    pub currency: String,
    pub amount: i64,
    pub day: i64,
}
pub fn suggestions(
    bank: &[(UnmatchedBankTransaction, i64)],
    targets: &[Target],
) -> Vec<MatchSuggestion> {
    let mut result = vec![];
    for (t, day) in bank {
        let currency = t.currency.trim();
        if currency.is_empty() {
            continue;
        }
        for target in targets {
            if !target.currency.trim().eq_ignore_ascii_case(currency) {
                continue;
            }
            let days_apart = day.abs_diff(target.day);
            let difference = t
                .amount_minor_units
                .unsigned_abs()
                .abs_diff(target.amount.unsigned_abs());
            let score = difference as f64 + days_apart as f64 * 100.;
            if score <= 500_000. {
                result.push(MatchSuggestion {
                    bank_feed_id: t.id,
                    target_type: target.kind.into(),
                    target_id: target.id,
                    amount_minor_units: target.amount,
                    days_apart: days_apart as i32,
                    score,
                })
            }
        }
    }
    result.sort_by(|a, b| a.score.total_cmp(&b.score));
    result.truncate(50);
    result
}

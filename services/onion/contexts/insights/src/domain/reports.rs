use super::Ranking;
use crate::reports::*;
const CATALOG: [(&str, &str, &str, &str); 9] = [
    (
        "revenue-monthly",
        "Monthly Revenue",
        "Month-by-month paid revenue over the last 12 months.",
        "revenue",
    ),
    (
        "revenue-daily",
        "Daily Revenue",
        "Paid revenue per day for a custom window.",
        "revenue",
    ),
    (
        "top-customers",
        "Top Customers",
        "Leaderboard of customers by lifetime spend.",
        "customers",
    ),
    (
        "invoice-aging",
        "Invoice Aging",
        "A/R aging buckets with outstanding balances.",
        "financial",
    ),
    (
        "expenses-category",
        "Expenses by Category",
        "Expense spend grouped by category.",
        "financial",
    ),
    (
        "best-sellers",
        "Best Sellers",
        "Top-selling SKUs over the last 30 days.",
        "products",
    ),
    (
        "slow-movers",
        "Slow Movers",
        "SKUs with no sales in a trailing window.",
        "products",
    ),
    (
        "shift-coverage",
        "Shift Coverage",
        "Scheduled vs completed shifts by week.",
        "operations",
    ),
    (
        "headcount",
        "Headcount",
        "Active staff count and period change.",
        "operations",
    ),
];
pub fn templates(
    p: Ranking,
    sort: &str,
    dir: &str,
    kind: &str,
) -> Result<ListReportTemplatesResponse, String> {
    let index = match sort {
        "" | "name" => 1,
        "type" => 3,
        "id" => 0,
        _ => return Err(format!("unsupported sort_by {sort:?}")),
    };
    if !matches!(dir, "" | "asc" | "desc") {
        return Err(format!("unsupported sort_dir {dir:?}"));
    }
    if !kind.is_empty() && !CATALOG.iter().any(|r| r.3 == kind) {
        return Err(format!("unsupported type {kind:?}"));
    }
    let mut rows = CATALOG
        .into_iter()
        .filter(|r| kind.is_empty() || r.3 == kind)
        .collect::<Vec<_>>();
    rows.sort_by_key(|r| ([r.0, r.1, r.2, r.3][index], r.0));
    if dir == "desc" {
        rows.reverse()
    }
    let pagination = Some(Box::new(p.pagination(rows.len() as i64)));
    let templates = rows
        .into_iter()
        .skip(p.offset() as usize)
        .take(p.limit as usize)
        .enumerate()
        .map(|(i, (_, name, description, kind))| ReportTemplate {
            id: i as i64 + 1,
            name: name.into(),
            description: description.into(),
            r#type: kind.into(),
            ..Default::default()
        })
        .collect();
    Ok(ListReportTemplatesResponse {
        templates,
        pagination,
    })
}
pub struct ScheduleOrder {
    pub(super) field: &'static str,
    pub(super) direction: &'static str,
}
impl ScheduleOrder {
    pub fn new(sort: &str, dir: &str) -> Result<Self, String> {
        let field = match sort {
            "" | "createdat" | "created_at" => "created_at",
            "updatedat" | "updated_at" => "updated_at",
            "recipient_email" | "recipient" => "LOWER(recipient)",
            "frequency" | "cadence" => "cadence",
            "channel" => "channel",
            "isactive" | "is_active" => "is_active",
            _ => return Err(format!("unsupported sort_by {sort:?}")),
        };
        let direction = match dir {
            "" | "desc" => "DESC",
            "asc" => "ASC",
            _ => return Err(format!("unsupported sort_dir {dir:?}")),
        };
        Ok(Self { field, direction })
    }
    pub fn sql(&self) -> String {
        format!("{} {}, created_at DESC,id DESC", self.field, self.direction)
    }
}

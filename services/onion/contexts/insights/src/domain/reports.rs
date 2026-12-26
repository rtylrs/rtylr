use super::Ranking;
use crate::reports::*;
// Keep the IDs previously returned by the default, name-ordered full list.
type TemplateRow = (i64, &'static str, &'static str, &'static str);
const CATALOG: [TemplateRow; 9] = [
    (
        6,
        "Monthly Revenue",
        "Month-by-month paid revenue over the last 12 months.",
        "revenue",
    ),
    (
        2,
        "Daily Revenue",
        "Paid revenue per day for a custom window.",
        "revenue",
    ),
    (
        9,
        "Top Customers",
        "Leaderboard of customers by lifetime spend.",
        "customers",
    ),
    (
        5,
        "Invoice Aging",
        "A/R aging buckets with outstanding balances.",
        "financial",
    ),
    (
        3,
        "Expenses by Category",
        "Expense spend grouped by category.",
        "financial",
    ),
    (
        1,
        "Best Sellers",
        "Top-selling SKUs over the last 30 days.",
        "products",
    ),
    (
        8,
        "Slow Movers",
        "SKUs with no sales in a trailing window.",
        "products",
    ),
    (
        7,
        "Shift Coverage",
        "Scheduled vs completed shifts by week.",
        "operations",
    ),
    (
        4,
        "Headcount",
        "Active staff count and period change.",
        "operations",
    ),
];
fn report_template((id, name, description, kind): TemplateRow) -> ReportTemplate {
    ReportTemplate {
        id,
        name: name.into(),
        description: description.into(),
        r#type: kind.into(),
        ..Default::default()
    }
}

pub fn template(id: i64) -> Option<ReportTemplate> {
    CATALOG.into_iter().find(|r| r.0 == id).map(report_template)
}

pub fn templates(
    p: Ranking,
    sort: &str,
    dir: &str,
    kind: &str,
) -> Result<ListReportTemplatesResponse, String> {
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
    match sort {
        "" | "name" => rows.sort_by_key(|r| (r.1, r.0)),
        "type" => rows.sort_by_key(|r| (r.3, r.0)),
        "id" => rows.sort_by_key(|r| r.0),
        _ => return Err(format!("unsupported sort_by {sort:?}")),
    }
    if dir == "desc" {
        rows.reverse()
    }
    let pagination = Some(Box::new(p.pagination(rows.len() as i64)));
    let templates = rows
        .into_iter()
        .skip(p.offset() as usize)
        .take(p.limit as usize)
        .map(report_template)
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

//! What narrows a History read. Every condition pushed here is wrapped in its
//! own brackets: an OR left open would reach past the business it belongs to.

use super::flags::FLAGGED;
use crate::domain::{AmountRange, Visibility};
use sqlx::{MySql, QueryBuilder};

/// Links whose record the reader never gets, so no filter may match on it.
const STRIPPED: &str = "l.action IN ('cash.legacy.linked','device.legacy.linked')";

pub(super) fn visible(q: &mut QueryBuilder<MySql>, visibility: &Visibility) {
    match visibility {
        Visibility::Business => {}
        Visibility::Locations(ids) => {
            // No location has the id -1, so with no ids at all nothing matches.
            q.push(" AND (l.branch_id IN (-1");
            for id in ids.iter().filter(|id| **id > 0) {
                q.push(",").push_bind(*id);
            }
            // A business-wide setting changed every location's till, so whoever
            // reads all of a location's History sees it there too.
            q.push(") OR (l.branch_id=0 AND l.action='device.settings_changed'))");
        }
        Visibility::Own { location, employee } => {
            q.push(" AND l.branch_id=")
                .push_bind(*location)
                .push(" AND l.employee_id=")
                .push_bind(*employee)
                // Flags are for the reviewers, and would tell a cashier where the limits are.
                .push(" AND l.action<>")
                .push_bind(FLAGGED);
        }
    }
}

/// The kinds a reader picks from. Closing a shift and a sale's exchange rate
/// are about the drawer, and a gift card about a customer.
pub(super) fn group(q: &mut QueryBuilder<MySql>, group: &str) {
    let prefixes: &[&str] = match group {
        "" => return,
        "cash" => &["cash.", "session.", "sale.cash."],
        "customer" => &["customer.", "gift_card."],
        other => {
            q.push(" AND l.action LIKE ")
                .push_bind(format!("{other}.%"));
            return;
        }
    };
    q.push(" AND (");
    for (at, prefix) in prefixes.iter().enumerate() {
        q.push(if at == 0 { "" } else { " OR " })
            .push("l.action LIKE ")
            // An underscore stands for any character in a pattern.
            .push_bind(format!("{}%", prefix.replace('_', "\\_")));
    }
    q.push(")");
}

/// The number at a path of a state, or NULL when it holds anything else.
fn number(state: &str, path: &str) -> String {
    let value = format!("JSON_EXTRACT({state},'{path}')");
    format!(
        "(CASE WHEN JSON_TYPE({value}) IN ('INTEGER','UNSIGNED INTEGER','DOUBLE','DECIMAL')
            OR (JSON_TYPE({value})='STRING' AND JSON_UNQUOTE({value}) REGEXP '^[-+]?[0-9]{{1,20}}([.][0-9]+)?$')
          THEN CAST(JSON_UNQUOTE({value}) AS DECIMAL(30,6)) END)"
    )
}

/// The record a line shows: as it became, else as it was.
const STATE: &str = "IF(JSON_TYPE(l.after_state)='OBJECT',l.after_state,l.before_state)";

/// The amount the till shows on a line (`lineSummary` in the shared reader).
/// `amounts.json` holds the cases both sides must agree on.
fn shown_amount() -> String {
    let discount = |state| format!("COALESCE({},0)", number(state, "$.discount_amount"));
    format!(
        "(CASE WHEN {STRIPPED} THEN NULL
            WHEN l.action='order.refunded' THEN {refunded}
            WHEN l.action='order.voided' THEN {voided}
            WHEN l.action='order.item_voided' THEN {item}
            WHEN l.action='order.discounted' THEN IF({now}>{was},{now}-{was},NULL)
            WHEN l.action LIKE 'order.%' THEN NULL
            WHEN l.action='session.close.counted' THEN {difference}
            ELSE {amount} END)",
        refunded = number("l.after_state", "$.amount"),
        voided = number("l.before_state", "$.total"),
        item = number("l.before_state", "$.item.total"),
        now = discount("l.after_state"),
        was = discount("l.before_state"),
        difference = number(STATE, "$.difference"),
        amount = number(STATE, "$.amount"),
    )
}

pub(super) fn amount(q: &mut QueryBuilder<MySql>, range: &AmountRange) {
    // An order says its currency in what it became, even when its amount is from before.
    let state = format!("IF(l.action LIKE 'order.%',l.after_state,{STATE})");
    let sides = [
        (shown_amount(), currency(&state, "$.currency")),
        (leg("out"), currency("l.after_state", "$.out.currency")),
        (leg("in"), currency("l.after_state", "$.in.currency")),
    ];
    q.push(" AND (");
    for (at, (amount, currency)) in sides.iter().enumerate() {
        q.push(if at == 0 { "(" } else { " OR (" })
            .push(currency)
            .push("=")
            .push_bind(range.currency.clone());
        for (bound, value) in [(">=", &range.min), ("<=", &range.max)] {
            if let Some(value) = value {
                q.push(" AND ABS(")
                    .push(amount)
                    .push(")")
                    .push(bound)
                    .push("CAST(")
                    .push_bind(value.clone())
                    .push(" AS DECIMAL(30,6))");
            }
        }
        q.push(")");
    }
    q.push(")");
}

/// One side of a currency swap, whose line shows both.
fn leg(side: &str) -> String {
    let amount = number("l.after_state", &format!("$.{side}.amount"));
    format!("IF(l.action='register.currency.swapped',{amount},NULL)")
}

fn currency(state: &str, path: &str) -> String {
    format!("UPPER(TRIM(JSON_UNQUOTE(JSON_EXTRACT({state},'{path}'))))")
}

/// Matches the name the line shows: the location's staff name, else the
/// account's, else the reviewer written on the line. It reads the selected
/// names, so it comes after every other condition.
pub(super) fn person(q: &mut QueryBuilder<MySql>, name: &str) {
    let escaped: String = name
        .chars()
        .flat_map(|c| {
            matches!(c, '!' | '%' | '_')
                .then_some('!')
                .into_iter()
                .chain([c])
        })
        .collect();
    // Text out of JSON compares by its bytes, so all three are put in one collation.
    let named = |value: &str| {
        format!("CONVERT(NULLIF(TRIM({value}),'') USING utf8mb4) COLLATE utf8mb4_unicode_ci")
    };
    q.push(" HAVING COALESCE(")
        .push(named("employee_name"))
        .push(",")
        .push(named("account_name"))
        .push(",")
        .push(named("reviewer_name"))
        .push(") LIKE ")
        .push_bind(format!("%{escaped}%"))
        .push(" ESCAPE '!'");
}

/// The reviewer written on the line, or nothing when the line hides its record.
pub(super) fn reviewer() -> String {
    format!(
        "IF({STRIPPED} OR JSON_TYPE(JSON_EXTRACT(l.after_state,'$.reviewed_by'))<>'STRING',NULL,
              JSON_UNQUOTE(JSON_EXTRACT(l.after_state,'$.reviewed_by')))"
    )
}

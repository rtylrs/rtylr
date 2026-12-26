//! What stock used without a sale cost, and what History and Finance are told of it.

use super::super::{batch::Posted, CostSlice};
use super::manual::StockError;
use crate::domain::{StockChange, StockUse};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{json, Map, Value};
use sqlx::{MySql, MySqlConnection, QueryBuilder};
use std::collections::BTreeMap;

pub(super) struct Business {
    currency: String,
    zone: chrono_tz::Tz,
}

pub(super) async fn business(conn: &mut MySqlConnection, b: i64) -> sqlx::Result<Business> {
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD'),COALESCE(timezone,'') FROM businesses WHERE id=?",
    )
    .bind(b)
    .fetch_optional(conn)
    .await?;
    let (currency, zone) = row.unwrap_or_else(|| ("USD".into(), String::new()));
    Ok(Business {
        currency,
        zone: zone.trim().parse().unwrap_or(chrono_tz::UTC),
    })
}

/// The products whose cost is kept in another currency than the business uses. A blank one is the
/// business's own.
async fn foreign(
    conn: &mut MySqlConnection,
    b: i64,
    base: &str,
    products: impl Iterator<Item = i64>,
) -> sqlx::Result<Vec<i64>> {
    let ids = products.collect::<Vec<_>>();
    let mut foreign = Vec::new();
    for batch in ids.chunks(500) {
        let mut query =
            QueryBuilder::<MySql>::new("SELECT id FROM erp_products WHERE business_id=");
        query
            .push_bind(b)
            .push(" AND COALESCE(NULLIF(UPPER(TRIM(currency)),''),")
            .push_bind(base)
            .push(")<>")
            .push_bind(base)
            .push(" AND id IN (");
        foreign.extend(
            super::id_list(query, batch)
                .build_query_scalar::<i64>()
                .fetch_all(&mut *conn)
                .await?,
        );
    }
    Ok(foreign)
}

const MILLION: f64 = 1_000_000.0;
/// Millionths of a quantity times millionths of a price, down to thousandths of the currency.
const TO_THOUSANDTHS: i128 = 1_000_000_000;

fn millionths(value: f64) -> i128 {
    (value * MILLION).round() as i128
}

#[derive(Debug, PartialEq)]
pub(super) struct Cost {
    /// Thousandths of the business's currency. None when nothing is known.
    pub(super) amount: Option<i128>,
    pub(super) state: &'static str,
}

impl Cost {
    fn text(&self) -> Option<String> {
        self.amount
            .map(|amount| format!("{}.{:03}", amount / 1000, amount % 1000))
    }
}

/// Adds the lines up once in whole numbers. A line is the quantity needed, in thousandths, and the
/// layers it used, or None when its cost cannot be read in the business's currency. A layer without
/// a price says nothing about what the stock cost.
fn total<'a>(
    lines: impl Iterator<Item = (i64, Option<&'a [CostSlice]>)>,
    mut complete: bool,
) -> Cost {
    let (mut sum, mut foreign) = (0_i128, false);
    for (needed, slices) in lines {
        let mut covered = 0;
        for slice in slices.unwrap_or_default() {
            let price = millionths(slice.unit_cost);
            if price > 0 {
                let quantity = millionths(slice.quantity);
                covered += quantity;
                sum += quantity * price;
            }
        }
        foreign |= slices.is_none();
        complete &= covered >= i128::from(needed) * 1000;
    }
    match (sum > 0, foreign) {
        (false, true) => Cost {
            amount: None,
            state: "other_currency",
        },
        (false, false) => Cost {
            amount: None,
            state: "none",
        },
        (true, _) => Cost {
            amount: Some((sum + TO_THOUSANDTHS / 2) / TO_THOUSANDTHS),
            state: if complete { "full" } else { "partial" },
        },
    }
}

/// What an entry took out of stock.
#[derive(Default)]
pub(super) struct Taken {
    /// Thousandths of each counted product, with what moving it did.
    pub(super) lines: BTreeMap<i64, (i64, Posted)>,
    /// An ingredient is deleted or not counted, so its cost is not known.
    pub(super) incomplete: bool,
}

impl Taken {
    pub(super) fn movement(&self) -> i64 {
        self.lines
            .values()
            .map(|(_, line)| line.id)
            .max()
            .unwrap_or_default()
    }
    async fn cost(
        &self,
        conn: &mut MySqlConnection,
        b: i64,
        business: &Business,
    ) -> sqlx::Result<Cost> {
        let foreign = foreign(conn, b, &business.currency, self.lines.keys().copied()).await?;
        let lines = self.lines.iter().map(|(id, (needed, line))| {
            (
                *needed,
                (!foreign.contains(id)).then_some(line.used.as_slice()),
            )
        });
        Ok(total(lines, !self.incomplete && !self.lines.is_empty()))
    }
    fn stock_state(&self) -> Option<&'static str> {
        if self.lines.is_empty() {
            Some("not_counted")
        } else if self.lines.values().any(|(_, line)| line.after < 0.0) {
            Some("below_zero")
        } else {
            None
        }
    }
}

/// The person and the order an entry names, found at its own location.
#[derive(Default)]
pub(super) struct Named {
    staff: Option<(String, bool)>,
    order: Option<String>,
}

pub(super) async fn named(
    conn: &mut MySqlConnection,
    b: i64,
    location: i64,
    stock_use: &StockUse,
) -> Result<Named, StockError> {
    let mut named = Named::default();
    if let Some(user) = stock_use.related_user {
        // Someone who left the roster since still had the meal.
        named.staff = sqlx::query_as::<_, (String, bool)>(
            "SELECT COALESCE(name,''),COALESCE(is_active,FALSE) FROM pos_users
             WHERE business_id=? AND location_id=? AND user_id=? ORDER BY is_active DESC,id DESC LIMIT 1",
        )
        .bind(b)
        .bind(location)
        .bind(user)
        .fetch_optional(&mut *conn)
        .await?;
        if named.staff.is_none() {
            return Err(StockError::UnknownStaff);
        }
    }
    if let Some(order) = stock_use.order {
        named.order = sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(o.order_number,'') FROM pos_orders o
             LEFT JOIN pos_sessions s ON s.id=o.session_id AND s.business_id=o.business_id
             WHERE o.business_id=? AND o.id=?
             AND COALESCE(NULLIF(o.location_id,0),NULLIF(o.branch_id,0),NULLIF(s.location_id,0),0)=?",
        )
        .bind(b)
        .bind(order)
        .bind(location)
        .fetch_optional(&mut *conn)
        .await?;
        if named.order.is_none() {
            return Err(StockError::UnknownOrder);
        }
    }
    Ok(named)
}

/// A product or menu item as the entry found it.
pub(super) struct Used {
    pub(super) name: String,
    pub(super) unit: String,
    pub(super) active: bool,
}

pub(super) struct Record<'a> {
    pub(super) business: i64,
    pub(super) id: i64,
    pub(super) input: &'a StockChange,
    pub(super) stock_use: &'a StockUse,
    pub(super) named: Named,
    pub(super) product: Used,
    pub(super) taken: Taken,
    /// The Register is on, so Finance is told too.
    pub(super) register: bool,
}

pub(super) fn quantity(value: f64, unit: &str) -> String {
    let shown = (value * 1000.0).round() / 1000.0;
    format!("{shown} {}", unit.trim()).trim_end().to_string()
}

fn action(kind: &str) -> &'static str {
    match kind {
        "staff_meal" => "stock.staff_meal",
        "used_in_service" => "stock.used_in_service",
        _ => "stock.wasted",
    }
}

fn instant(at: NaiveDateTime) -> DateTime<Utc> {
    at.and_utc()
}

impl Record<'_> {
    /// Keeps the cost with the entry, writes its History line and leaves Finance one fact when
    /// something is known to have been spent.
    pub(super) async fn finish(self, conn: &mut MySqlConnection) -> Result<i64, StockError> {
        let business = business(conn, self.business).await?;
        let cost = self.taken.cost(conn, self.business, &business).await?;
        let amount = cost.text();
        let currency = amount.as_ref().map(|_| business.currency.as_str());
        let movement = self.taken.movement();
        sqlx::query(
            "UPDATE pos_stock_uses SET movement_id=?,cost=?,cost_currency=?,cost_state=? WHERE business_id=? AND id=?",
        )
        .bind(movement)
        .bind(&amount)
        .bind(currency)
        .bind(cost.state)
        .bind(self.business)
        .bind(self.id)
        .execute(&mut *conn)
        .await?;
        self.write_history(conn, &cost, amount.as_deref(), currency)
            .await?;
        if let Some(amount) = amount.filter(|_| self.register && cost.amount > Some(0)) {
            self.tell_finance(conn, &business, &amount).await?;
        }
        Ok(movement)
    }

    async fn write_history(
        &self,
        conn: &mut MySqlConnection,
        cost: &Cost,
        amount: Option<&str>,
        currency: Option<&str>,
    ) -> sqlx::Result<()> {
        let mut state = Map::new();
        let mut say = |field: &str, value: Option<Value>| {
            if let Some(value) = value {
                state.insert(field.into(), value);
            }
        };
        let used = self.stock_use;
        say("name", Some(json!(self.product.name)));
        say(
            "quantity",
            Some(json!(quantity(self.input.quantity, &self.product.unit))),
        );
        if let Some((name, active)) = &self.named.staff {
            say("staff_name", Some(json!(name)));
            say("staff_state", (!active).then(|| json!("left")));
        }
        say("order_number", self.named.order.as_ref().map(|v| json!(v)));
        say("actor_state", (!used.actor_verified).then(|| json!("left")));
        say(
            "product_state",
            (!self.product.active).then(|| json!("inactive")),
        );
        say("stock_state", self.taken.stock_state().map(|v| json!(v)));
        say("cost", amount.map(|v| json!(v)));
        say("cost_currency", currency.map(|v| json!(v)));
        say("cost_state", Some(json!(cost.state)));
        say(
            "occurred_at",
            used.occurred_at
                .map(|at| json!(instant(at).to_rfc3339_opts(chrono::SecondsFormat::Secs, true))),
        );
        let action = action(used.kind);
        sqlx::query(
            "INSERT INTO pos_audit_log(business_id,branch_id,employee_id,pos_user_id,recorded_by_user_id,action,
             entity_type,entity_id,details,reason,note,after_state,history_key)
             VALUES(?,?,?,?,?,?,'stock_use',?,'{}',?,?,?,?)",
        )
        .bind(self.business)
        .bind(self.input.branch)
        .bind(self.input.employee)
        .bind(used.roster)
        .bind(used.recorded_by)
        .bind(action)
        .bind(self.id)
        .bind(used.reason.as_deref().unwrap_or_default())
        .bind(used.note.as_deref().unwrap_or_default())
        .bind(Value::Object(state).to_string())
        .bind(format!("{action}:{}", self.id))
        .execute(conn)
        .await?;
        Ok(())
    }

    async fn tell_finance(
        &self,
        conn: &mut MySqlConnection,
        business: &Business,
        amount: &str,
    ) -> sqlx::Result<()> {
        let location = sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(name,'') FROM pos_locations WHERE business_id=? AND id=?",
        )
        .bind(self.business)
        .bind(self.input.branch)
        .fetch_one(&mut *conn)
        .await?;
        let day = self
            .stock_use
            .occurred_at
            .map_or_else(Utc::now, instant)
            .with_timezone(&business.zone)
            .date_naive();
        let payload = json!({
            "use_kind": self.stock_use.kind,
            "location_id": self.input.branch,
            "location_name": location,
            "product_name": self.product.name,
            "quantity": quantity(self.input.quantity, &self.product.unit),
            "cost": amount,
            "currency": business.currency,
            "occurred_on": day.to_string(),
        });
        sqlx::query(
            "INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
             VALUES(?,'pos_stock_use_recorded','pos_stock_use',?,?,?,UTC_TIMESTAMP())",
        )
        .bind(self.business)
        .bind(self.id)
        .bind(payload.to_string())
        .bind(format!("pos_stock_use_recorded:pos_stock_use:{}", self.id))
        .execute(conn)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice(quantity: f64, unit_cost: f64) -> CostSlice {
        CostSlice {
            quantity,
            unit_cost,
        }
    }

    #[test]
    fn a_cost_is_added_up_in_whole_numbers_and_rounded_once() {
        let first = [slice(0.1, 0.1), slice(0.2, 0.1)];
        let second = [slice(0.333, 0.005)];
        let cost = total(
            [(300, Some(&first[..])), (333, Some(&second[..]))].into_iter(),
            true,
        );
        // 0.03 and 0.001665: rounding each line first would lose or add a thousandth.
        assert_eq!((cost.amount, cost.state), (Some(32), "full"));
        assert_eq!(cost.text().as_deref(), Some("0.032"));
    }

    #[test]
    fn a_missing_cost_is_never_taken_for_zero() {
        let priced = [slice(1.0, 2.0)];
        let free = [slice(1.0, 0.0)];
        let of = |lines: Vec<(i64, Option<&[CostSlice]>)>, complete| {
            let cost = total(lines.into_iter(), complete);
            (cost.amount, cost.state)
        };
        assert_eq!(of(vec![(1000, Some(&free))], true), (None, "none"));
        assert_eq!(of(vec![(1000, None)], true), (None, "other_currency"));
        assert_eq!(of(vec![], false), (None, "none"));
        // One of two was in stock at a price.
        assert_eq!(
            of(vec![(2000, Some(&priced))], true),
            (Some(2000), "partial")
        );
        assert_eq!(
            of(vec![(1000, Some(&priced)), (1000, None)], true),
            (Some(2000), "partial")
        );
        assert_eq!(
            of(vec![(1000, Some(&priced))], false),
            (Some(2000), "partial")
        );
        assert_eq!(of(vec![(1000, Some(&priced))], true), (Some(2000), "full"));
    }

    #[test]
    fn quantities_read_as_they_were_typed() {
        assert_eq!(quantity(3.0, "l"), "3 l");
        assert_eq!(quantity(0.5, ""), "0.5");
        assert_eq!(quantity(1.2345, " kg "), "1.235 kg");
    }
}

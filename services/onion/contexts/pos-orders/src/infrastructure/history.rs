use crate::{
    application::resume::Actor,
    domain::{Order, OrderItem},
};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::collections::HashMap;

type Key<'a> = (i64, &'a str, u64, &'a str);
#[derive(Default)]
struct Counts<'a> {
    keys: Vec<Key<'a>>,
    quantities: HashMap<Key<'a>, f64>,
}
impl<'a> Counts<'a> {
    fn live(items: &'a [OrderItem]) -> Self {
        let mut counts = Self::default();
        for item in items.iter().filter(|i| i.status != "cancelled") {
            let key = (
                item.menu_item_id,
                item.name.as_str(),
                item.unit_price.to_bits(),
                item.notes.as_str(),
            );
            if !counts.quantities.contains_key(&key) {
                counts.keys.push(key)
            }
            *counts.quantities.entry(key).or_default() += item.quantity;
        }
        counts
    }
    fn named(&self, subtract: Option<&Self>) -> Vec<Value> {
        self.keys
            .iter()
            .filter_map(|key| {
                let quantity = self.quantities[key]
                    - subtract
                        .and_then(|s| s.quantities.get(key))
                        .copied()
                        .unwrap_or_default();
                (subtract.is_none() || quantity > 0.0)
                    .then(|| json!({"name":key.1,"quantity":quantity}))
            })
            .collect()
    }
}
fn state(order: &Order, counts: &Counts<'_>, currency: &str) -> Value {
    let mut state = json!({"total":order.total});
    if !currency.is_empty() {
        state["currency"] = json!(currency)
    }
    if !order.order_number.is_empty() {
        state["order_number"] = json!(order.order_number)
    }
    if !order.status.is_empty() {
        state["status"] = json!(order.status)
    }
    if order.discount_amount != 0.0 {
        state["discount_amount"] = json!(order.discount_amount)
    }
    if order.table_id != 0 {
        state["table_id"] = json!(order.table_id)
    }
    if !counts.keys.is_empty() {
        state["items"] = Value::Array(counts.named(None))
    }
    state
}
fn changes(before: &Order, after: &Order, currency: &str) -> Option<(Value, Value)> {
    let old = Counts::live(&before.items);
    let new = Counts::live(&after.items);
    let removed = old.named(Some(&new));
    let added = new.named(Some(&old));
    if removed.is_empty() && added.is_empty() {
        return None;
    }
    let mut result = state(after, &new, currency);
    if !removed.is_empty() {
        result["removed_items"] = Value::Array(removed)
    }
    if !added.is_empty() {
        result["added_items"] = Value::Array(added)
    }
    Some((state(before, &old, currency), result))
}

pub(super) enum Event<'a> {
    Reversal(&'a crate::domain::settlement::Reversal, Option<i64>),
    Changed,
    Discount(&'a crate::domain::adjustments::Discount),
    Split(&'a [i64]),
}
pub(super) async fn record(
    pool: &MySqlPool,
    before: &Order,
    business: i64,
    branch: i64,
    terminal: Option<i64>,
    actor: Actor,
    recorder: i64,
    event: Event<'_>,
) -> Result<(), ()> {
    let currency=sqlx::query_scalar::<_,String>("SELECT COALESCE(NULLIF(UPPER(TRIM(l.currency)),''),NULLIF(UPPER(TRIM(b.currency)),''),'USD')
        FROM businesses b LEFT JOIN pos_locations l ON l.business_id=b.id AND l.id=? WHERE b.id=?")
        .bind(before.location_id).bind(business).fetch_one(pool);
    let (after, currency) = tokio::join!(super::reads::detail(pool, business, before.id), currency);
    let after = after.ok();
    let currency = currency.unwrap_or_default();
    // The action has already committed, so a failed re-read must not drop its
    // line: keep what the action itself says and leave out the order's new state.
    let reread = || match &after {
        Some(after) => state(after, &Counts::default(), &currency),
        None if currency.is_empty() => json!({}),
        None => json!({ "currency": currency }),
    };
    let mut reason = "";
    let mut note = "";
    let (action, detail, old, new) = match event {
        Event::Reversal(input, id) => {
            reason = &input.reason;
            note = &input.note;
            let old = state(before, &Counts::default(), &currency);
            let mut new = reread();
            if let (Some(refund), Some(id)) = (&input.refund, id) {
                new["refund_id"] = json!(id);
                new["amount"] = json!(refund.amount);
                if !refund.approval.is_empty() {
                    new["approval"] = json!(refund.approval)
                }
                ("order.refunded", id.to_string(), old, new)
            } else {
                ("order.voided", "once".into(), old, new)
            }
        }
        Event::Changed => {
            let Some(after) = &after else {
                eprintln!(
                    "POS History order.changed for order {} of business {business} not recorded: order re-read failed",
                    before.id
                );
                return Err(());
            };
            let Some((old, new)) = changes(before, after, &currency) else {
                return Ok(());
            };
            ("order.changed", uuid::Uuid::new_v4().to_string(), old, new)
        }
        Event::Discount(d) => {
            reason = &d.reason;
            note = &d.note;
            let mut new = reread();
            new["discount_type"] = json!(d.kind);
            new["discount_value"] = json!(d.value);
            (
                "order.discounted",
                uuid::Uuid::new_v4().to_string(),
                state(before, &Counts::default(), &currency),
                new,
            )
        }
        Event::Split(ids) => {
            let mut new = reread();
            new["into_order_ids"] = json!(ids);
            let detail = format!(
                "[{}]",
                ids.iter().map(i64::to_string).collect::<Vec<_>>().join(" ")
            );
            (
                "order.split",
                detail,
                state(before, &Counts::default(), &currency),
                new,
            )
        }
    };
    if after.is_none() {
        eprintln!(
            "POS History {action} for order {} of business {business} recorded without the order's new state: order re-read failed",
            before.id
        );
    }
    let key = format!("{action}:{}:{detail}", before.id);
    sqlx::query("INSERT INTO pos_audit_log
        (business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id,
        details,reason,note,before_state,after_state,history_key)
        VALUES (?,?,?,?,?,?,?,?,'order',?,'{}',?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
        .bind(business).bind(branch).bind(terminal).bind((before.session_id>0).then_some(before.session_id))
        .bind(actor.employee).bind(actor.roster).bind(recorder).bind(action).bind(before.id).bind(reason).bind(note).bind(old.to_string()).bind(new.to_string()).bind(key)
        .execute(pool).await.map_err(|error| eprintln!("POS History {action} for order {} of business {business} not recorded: {error}", before.id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_ignores_cancelled_and_regrouped_lines_but_distinguishes_notes() {
        let line = |quantity, notes: &str| OrderItem {
            name: "Tea".into(),
            quantity,
            notes: notes.into(),
            ..Default::default()
        };
        let mut cancelled = line(9.0, "");
        cancelled.status = "cancelled".into();
        let before = Order {
            items: vec![line(1.0, ""), line(2.0, ""), cancelled],
            ..Default::default()
        };
        let mut after = Order {
            items: vec![line(3.0, "")],
            ..Default::default()
        };
        assert!(changes(&before, &after, "USD").is_none());
        after.items = vec![line(1.0, ""), line(2.0, "iced")];
        let (_, state) = changes(&before, &after, "USD").unwrap();
        assert_eq!(state["removed_items"][0]["quantity"], 2.0);
        assert_eq!(state["added_items"][0]["quantity"], 2.0);
    }
}

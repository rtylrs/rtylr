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

/// A saved refund and the drawer it was paid from.
pub(super) struct PaidOut {
    pub refund: i64,
    pub session: Option<i64>,
}
pub(super) enum Event<'a> {
    Reversal(&'a crate::domain::settlement::Reversal, Option<PaidOut>),
    Changed,
    Discount(&'a crate::domain::adjustments::Discount),
    Split(&'a [i64]),
    /// The driver before and after.
    Driver(
        Option<&'a crate::domain::driver::Driver>,
        Option<&'a crate::domain::driver::Driver>,
    ),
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
    // `partial` tells History that a field missing here is unknown, not removed.
    let reread = || match &after {
        Some(after) => state(after, &Counts::default(), &currency),
        None if currency.is_empty() => json!({ "partial": true }),
        None => json!({ "partial": true, "currency": currency }),
    };
    let mut reason = "";
    let mut note = "";
    let mut session = (before.session_id > 0).then_some(before.session_id);
    let (action, detail, old, new) = match event {
        Event::Reversal(input, paid) => {
            reason = &input.reason;
            note = &input.note;
            let old = state(before, &Counts::default(), &currency);
            let mut new = reread();
            if !input.approval.is_empty() {
                new["approval"] = json!(input.approval)
            }
            if let (Some(refund), Some(paid)) = (&input.refund, paid) {
                new["refund_id"] = json!(paid.refund);
                new["amount"] = json!(refund.amount);
                if let Some(cash) = refund.cash {
                    new["cash_amount"] = json!(cash)
                }
                // The line belongs to the shift the refund was made in, which
                // is not always the one that made the sale.
                if let Some(drawer) = paid.session {
                    new["session_id"] = json!(drawer);
                    session = Some(drawer)
                }
                ("order.refunded", paid.refund.to_string(), old, new)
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
        Event::Driver(from, to) => {
            let named = |mut state: Value, driver: Option<&crate::domain::driver::Driver>| {
                if let Some(driver) = driver {
                    state["driver_user_id"] = json!(driver.user);
                    state["driver_name"] = json!(driver.name);
                }
                state
            };
            (
                match (from, to) {
                    (_, None) => "order.driver_cleared",
                    (None, Some(_)) => "order.driver_assigned",
                    (Some(_), Some(_)) => "order.driver_changed",
                },
                // The same two drivers can swap more than once.
                uuid::Uuid::new_v4().to_string(),
                named(state(before, &Counts::default(), &currency), from),
                named(reread(), to),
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
        .bind(business).bind(branch).bind(terminal).bind(session)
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

    async fn order(pool: &MySqlPool, business: i64, total: i64) -> sqlx::Result<i64> {
        let id = sqlx::query("INSERT INTO pos_orders (owner_id,business_id,order_number,status,total,payment_status,amount_paid)
            VALUES (?,?,UUID(),'pending',?,'unpaid',0)")
            .bind(business).bind(business).bind(total)
            .execute(pool).await?.last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }

    async fn lines(
        pool: &MySqlPool,
        business: i64,
        order: i64,
    ) -> sqlx::Result<Vec<(String, String, String, Value, Value)>> {
        let rows = sqlx::query_as::<_, (String, String, String, Option<String>, Option<String>)>(
            "SELECT action,reason,note,CAST(before_state AS CHAR),CAST(after_state AS CHAR) FROM pos_audit_log
              WHERE business_id=? AND entity_type='order' AND entity_id=? ORDER BY id",
        )
        .bind(business)
        .bind(order)
        .fetch_all(pool)
        .await?;
        let parse =
            |s: Option<String>| s.map_or(Value::Null, |s| serde_json::from_str(&s).unwrap());
        Ok(rows
            .into_iter()
            .map(|(action, reason, note, before, after)| {
                (action, reason, note, parse(before), parse(after))
            })
            .collect())
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
    async fn history_keeps_the_line_when_the_order_reread_fails() -> sqlx::Result<()> {
        use crate::domain::{
            adjustments::Discount,
            settlement::{Refund, Reversal},
        };
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1_000_000;
        let other = business + 1;
        sqlx::query("INSERT INTO businesses (id,name,owner_id,currency) VALUES (?,CONCAT('History ',?),?,'LBP'),(?,CONCAT('History ',?),?,'KWD')")
            .bind(business).bind(business).bind(business).bind(other).bind(other).bind(other)
            .execute(&pool).await?;
        let lost = order(&pool, business, 20).await?;
        let kept = order(&pool, other, 35).await?;
        let read = |business, id| super::super::reads::detail(&pool, business, id);
        let before = read(business, lost)
            .await
            .ok()
            .expect("order readable before the action");
        let theirs = read(other, kept)
            .await
            .ok()
            .expect("order readable before the action");
        // The action has committed; the re-read for History now fails.
        sqlx::query("DELETE FROM pos_orders WHERE business_id=? AND id=?")
            .bind(business)
            .bind(lost)
            .execute(&pool)
            .await?;
        sqlx::query("UPDATE pos_orders SET status='voided' WHERE business_id=? AND id=?")
            .bind(other)
            .bind(kept)
            .execute(&pool)
            .await?;

        let actor = || Actor {
            employee: 7,
            roster: Some(70),
        };
        let void = Reversal {
            reason: "wrong order".into(),
            note: "guest left".into(),
            refund: None,
            approval: "override",
            scope: onion_platform::auth::PosLocationScope::BusinessWide,
        };
        let refund = Reversal {
            reason: "returned".into(),
            note: String::new(),
            refund: Some(Refund {
                amount: 12.5,
                cash: Some(2.5),
                key: Some("history-refund".into()),
            }),
            approval: "override",
            scope: onion_platform::auth::PosLocationScope::BusinessWide,
        };
        let discount = Discount {
            kind: "fixed",
            value: 5.0,
            reason: "regular".into(),
            note: "owner".into(),
        };
        let children = [lost + 100, lost + 101];
        for _ in 0..2 {
            for event in [
                Event::Reversal(&void, None),
                Event::Reversal(
                    &refund,
                    Some(PaidOut {
                        refund: 4242,
                        session: Some(77),
                    }),
                ),
                Event::Split(&children),
            ] {
                assert!(record(&pool, &before, business, 3, None, actor(), 9, event)
                    .await
                    .is_ok());
            }
        }
        assert!(record(
            &pool,
            &before,
            business,
            3,
            None,
            actor(),
            9,
            Event::Discount(&discount)
        )
        .await
        .is_ok());
        assert!(record(
            &pool,
            &before,
            business,
            3,
            None,
            actor(),
            9,
            Event::Changed
        )
        .await
        .is_err());
        assert!(record(
            &pool,
            &theirs,
            other,
            3,
            None,
            actor(),
            9,
            Event::Reversal(&void, None)
        )
        .await
        .is_ok());

        let ours = lines(&pool, business, lost).await?;
        let actions: Vec<_> = ours.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(
            actions,
            [
                "order.voided",
                "order.refunded",
                "order.split",
                "order.discounted"
            ]
        );
        let (_, reason, note, old, new) = &ours[0];
        assert_eq!(
            (reason.as_str(), note.as_str()),
            ("wrong order", "guest left")
        );
        assert_eq!(old["total"].as_f64(), Some(20.0));
        assert_eq!(
            new,
            &serde_json::json!({"partial": true, "currency": "LBP", "approval": "override"})
        );
        let new = &ours[1].4;
        assert_eq!(
            (new["amount"].as_f64(), new["refund_id"].as_i64()),
            (Some(12.5), Some(4242))
        );
        assert_eq!(
            (new["cash_amount"].as_f64(), new["session_id"].as_i64()),
            (Some(2.5), Some(77))
        );
        assert_eq!(new["approval"], "override");
        assert_eq!(new["partial"], true);
        assert_eq!(ours[2].4["into_order_ids"], serde_json::json!(children));
        assert_eq!(ours[2].4["partial"], true);
        let (_, reason, note, _, new) = &ours[3];
        assert_eq!((reason.as_str(), note.as_str()), ("regular", "owner"));
        assert_eq!(
            (
                new["discount_type"].as_str(),
                new["discount_value"].as_f64()
            ),
            (Some("fixed"), Some(5.0))
        );
        assert!(new.get("discount_amount").is_none(), "{new}");
        assert_eq!(new["partial"], true);

        let theirs = lines(&pool, other, kept).await?;
        assert_eq!(theirs.len(), 1);
        let new = &theirs[0].4;
        assert_eq!(
            (
                theirs[0].0.as_str(),
                new["status"].as_str(),
                new["currency"].as_str()
            ),
            ("order.voided", Some("voided"), Some("KWD"))
        );
        assert_eq!(new["total"].as_f64(), Some(35.0));
        assert!(new.get("partial").is_none(), "{new}");
        assert!(lines(&pool, other, lost).await?.is_empty());
        assert!(lines(&pool, business, kept).await?.is_empty());

        for (tenant, id) in [(business, lost), (other, kept)] {
            sqlx::query("DELETE FROM pos_audit_log WHERE business_id=? AND entity_type='order' AND entity_id=?")
                .bind(tenant).bind(id).execute(&pool).await?;
            sqlx::query("DELETE FROM pos_orders WHERE business_id=? AND id=?")
                .bind(tenant)
                .bind(id)
                .execute(&pool)
                .await?;
            sqlx::query("DELETE FROM businesses WHERE id=?")
                .bind(tenant)
                .execute(&pool)
                .await?;
        }
        Ok(())
    }
}

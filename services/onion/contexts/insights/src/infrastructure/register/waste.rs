use super::{Store, Window};
use crate::domain::register::waste::{combine, Event, Valued};
use chrono::NaiveDateTime;
use onion_erp_stock_transfers::infrastructure::pos::lookup_locations;
use sqlx::QueryBuilder;
use std::collections::{BTreeMap, BTreeSet};

impl Store {
    pub async fn waste(&self, b: i64, w: &Window) -> sqlx::Result<Vec<Valued>> {
        let mut tx = self.0.begin().await?;
        let branches=sqlx::query_as::<_,(i64,String,i64)>("SELECT id,TRIM(COALESCE(name,'')),COALESCE(warehouse_id,0) FROM pos_locations WHERE business_id=? ORDER BY id").bind(b).fetch_all(&mut *tx).await?;
        let mut names = BTreeMap::new();
        let mut linked = BTreeMap::<i64, Vec<i64>>::new();
        for (id, name, warehouse) in branches {
            names.insert(id, name);
            if warehouse > 0 {
                linked.entry(warehouse).or_default().push(id)
            }
        }
        let pos = |id: i64| {
            names
                .get(&id)
                .filter(|v| !v.is_empty())
                .map(|v| (format!("pos:{id}"), v.clone()))
        };
        let mut direct = BTreeMap::new();
        let mut displays = BTreeMap::new();
        let locations=sqlx::query_as::<_,(i64,String,i64,String)>("SELECT id,source_table,source_id,TRIM(COALESCE(name,'')) FROM stock_locations WHERE business_id=? ORDER BY id").bind(b).fetch_all(&mut *tx).await?;
        for (id, table, source, name) in locations {
            let display = match table.as_str() {
                "pos_locations" => {
                    direct.entry(source).or_insert(id);
                    pos(source)
                }
                "erp_warehouses" => linked
                    .get(&source)
                    .filter(|ids| ids.len() == 1)
                    .and_then(|ids| pos(ids[0])),
                _ => None,
            };
            displays.insert(id, display.unwrap_or_else(|| (format!("stock:{id}"), name)));
        }
        let mut legacy = vec![];
        let movements=sqlx::query_as::<_,(i64,i64,i64,i64,NaiveDateTime)>("SELECT id,branch_id,product_id,CAST(TRUNCATE(ABS(quantity)*1000,0) AS SIGNED),CAST(created_at AS DATETIME(6)) FROM pos_stock_movements WHERE business_id=? AND type='waste' AND created_at>=? AND created_at<? AND (? IS NULL OR branch_id=?) ORDER BY id")
            .bind(b).bind(w.start).bind(w.end).bind(w.location).bind(w.location).fetch_all(&mut *tx).await?;
        let used = movements
            .iter()
            .map(|m| m.1)
            .chain(w.location)
            .filter(|branch| names.contains_key(branch))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let preferred = lookup_locations(&mut tx, b, &used).await?;
        for (id, branch, product, quantity, time) in movements {
            let alternate = direct.get(&branch).copied().unwrap_or_default();
            let location = preferred
                .get(&branch)
                .copied()
                .filter(|v| *v > 0)
                .unwrap_or(alternate);
            legacy.push(Event {
                id,
                product,
                quantity,
                time,
                location,
                alternate,
                display: pos(branch).unwrap_or_default(),
            });
        }
        // The ledger calls staff meals and stock used in service waste too, but nobody wasted them.
        let mut ledger = vec![];
        let entries=sqlx::query_as::<_,(i64,i64,i64,i64,NaiveDateTime)>("SELECT CAST(IF(reference_type='pos_stock_movement',COALESCE(reference_id,0),0) AS SIGNED),location_id,product_id,CAST(TRUNCATE(ABS(quantity_change)*1000,0) AS SIGNED),CAST(created_at AS DATETIME(6)) FROM stock_ledger WHERE business_id=? AND entry_type='waste' AND created_at>=? AND created_at<?
            AND NOT EXISTS (SELECT 1 FROM pos_stock_uses u WHERE stock_ledger.reference_type='pos_stock_use' AND u.business_id=stock_ledger.business_id AND u.id=stock_ledger.reference_id AND u.use_kind<>'waste')").bind(b).bind(w.start).bind(w.end).fetch_all(&mut *tx).await?;
        for (id, location, product, quantity, time) in entries {
            if w.location.is_some_and(|branch| {
                preferred.get(&branch) != Some(&location) && direct.get(&branch) != Some(&location)
            }) {
                continue;
            }
            ledger.push(Event {
                id,
                product,
                quantity,
                time,
                location,
                alternate: 0,
                display: displays.get(&location).cloned().unwrap_or_default(),
            });
        }
        let events = combine(ledger, legacy);
        let ids = events
            .iter()
            .map(|e| e.product)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut products = BTreeMap::new();
        let mut layers = BTreeMap::<i64, Vec<(i64, NaiveDateTime, i64)>>::new();
        for batch in ids.chunks(500) {
            let mut query=QueryBuilder::new("SELECT id,TRIM(COALESCE(name,'')),TRIM(COALESCE(unit,'')),UPPER(TRIM(COALESCE(currency,''))),CAST(TRUNCATE(COALESCE(cost_price,0)*1000000,0) AS SIGNED) FROM erp_products WHERE business_id=");
            query.push_bind(b).push(" AND id IN (");
            let mut list = query.separated(",");
            for id in batch {
                list.push_bind(*id);
            }
            for (id, name, unit, currency, cost) in query
                .push(")")
                .build_query_as::<(i64, String, String, String, i64)>()
                .fetch_all(&mut *tx)
                .await?
            {
                products.insert(id, (name, unit, currency, cost));
            }
            let mut query=QueryBuilder::new("SELECT product_id,location_id,CAST(received_at AS DATETIME(6)),CAST(TRUNCATE(unit_cost*1000000,0) AS SIGNED) FROM inventory_cost_layers WHERE business_id=");
            query
                .push_bind(b)
                .push(" AND unit_cost>0 AND received_at<")
                .push_bind(w.end)
                .push(" AND product_id IN (");
            let mut list = query.separated(",");
            for id in batch {
                list.push_bind(*id);
            }
            for (id, location, time, cost) in query
                .push(") ORDER BY received_at DESC,id DESC")
                .build_query_as::<(i64, i64, NaiveDateTime, i64)>()
                .fetch_all(&mut *tx)
                .await?
            {
                if cost > 0 {
                    layers.entry(id).or_default().push((location, time, cost))
                }
            }
        }
        tx.commit().await?;
        Ok(events
            .into_iter()
            .map(|event| {
                let (product_name, unit, mut currency, fallback) =
                    products.get(&event.product).cloned().unwrap_or_default();
                if currency.is_empty() {
                    currency = w.base.clone()
                }
                let layer = layers.get(&event.product).and_then(|rows| {
                    let mut eligible = rows.iter().filter(|r| r.1 <= event.time);
                    eligible
                        .clone()
                        .find(|r| event.location > 0 && r.0 == event.location)
                        .or_else(|| eligible.next())
                        .map(|r| r.2)
                });
                Valued {
                    event,
                    product_name,
                    unit,
                    currency,
                    fallback,
                    layer,
                }
            })
            .collect())
    }
}

use super::*;
use std::collections::HashMap;
pub struct Event {
    pub id: i64,
    pub product: i64,
    pub quantity: i64,
    pub time: NaiveDateTime,
    pub location: i64,
    pub alternate: i64,
    pub display: (String, String),
}
pub fn combine(mut ledger: Vec<Event>, legacy: Vec<Event>) -> Vec<Event> {
    let mut refs = BTreeSet::new();
    let mut counts = HashMap::new();
    let signature = |e: &Event, loc| (loc, e.product, e.quantity, e.time.and_utc().timestamp());
    for e in &ledger {
        if e.id > 0 {
            refs.insert(e.id);
        }
        *counts.entry(signature(e, e.location)).or_insert(0) += 1;
    }
    for e in legacy {
        if refs.contains(&e.id) {
            continue;
        }
        let duplicate = [e.location, e.alternate]
            .into_iter()
            .filter(|v| *v > 0)
            .any(|loc| {
                if let Some(n) = counts.get_mut(&signature(&e, loc)).filter(|n| **n > 0) {
                    *n -= 1;
                    true
                } else {
                    false
                }
            });
        if !duplicate {
            ledger.push(e)
        }
    }
    ledger
}
pub struct Valued {
    pub event: Event,
    pub product_name: String,
    pub unit: String,
    pub currency: String,
    pub layer: Option<i64>,
    pub fallback: i64,
}
#[derive(Default)]
struct Group {
    label: String,
    unit: String,
    quantity: i64,
    count: i64,
    missing: i64,
    totals: Totals,
}
pub fn summarize(
    w: Window,
    p: Ranking,
    group_by: String,
    rows: Vec<Valued>,
) -> GetWasteCostReportResponse {
    let product = group_by == "product";
    let mut groups = BTreeMap::<String, Group>::new();
    let mut totals = Totals::new();
    let (mut layers, mut fallback, mut missing) = (0, 0, 0);
    for row in rows {
        let e = row.event;
        if e.quantity <= 0 {
            continue;
        }
        let (mut key, label) = if product {
            (e.product.to_string(), row.product_name)
        } else {
            e.display
        };
        if label.is_empty() {
            key = "unassigned".into()
        }
        let g = groups.entry(key).or_default();
        if product && !label.is_empty() {
            g.unit = row.unit
        }
        g.label = label;
        g.count += 1;
        g.quantity += e.quantity;
        let cost = if let Some(c) = row.layer {
            layers += 1;
            c
        } else if row.fallback > 0 {
            fallback += 1;
            row.fallback
        } else {
            missing += 1;
            g.missing += 1;
            continue;
        };
        let value = ((i128::from(e.quantity) * i128::from(cost) + 500_000) / 1_000_000) as i64;
        totals.entry(row.currency.clone()).or_default().0 += value;
        g.totals.entry(row.currency).or_default().0 += value;
    }
    let mut rows = groups.into_iter().collect::<Vec<_>>();
    rows.sort_by(|(ka, a), (kb, b)| {
        b.totals
            .get(&w.base)
            .cmp(&a.totals.get(&w.base))
            .then(b.count.cmp(&a.count))
            .then(a.label.is_empty().cmp(&b.label.is_empty()))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
            .then(ka.cmp(kb))
    });
    let pagination = Some(Box::new(p.pagination(rows.len() as i64)));
    let groups = rows
        .into_iter()
        .skip(p.offset() as usize)
        .take(p.limit as usize)
        .map(|(key, g)| WasteCostGroup {
            key,
            is_unassigned: g.label.is_empty(),
            label: g.label,
            unit: (!g.unit.is_empty()).then_some(g.unit),
            quantity: product.then(|| {
                Money(g.quantity)
                    .format(3)
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            }),
            entry_count: clamp(g.count),
            estimated_entry_count: clamp(g.count - g.missing),
            missing_cost_entry_count: clamp(g.missing),
            totals: amounts(g.totals),
        })
        .collect();
    GetWasteCostReportResponse {
        from: w.from,
        to: w.to,
        timezone: w.timezone,
        group_by,
        entry_count: clamp(layers + fallback + missing),
        is_estimated: layers + fallback > 0,
        cost_layer_entry_count: clamp(layers),
        fallback_product_cost_entry_count: clamp(fallback),
        missing_cost_entry_count: clamp(missing),
        totals: amounts(totals),
        groups,
        pagination,
    }
}

pub fn products(raw: &str) -> Result<Vec<i64>, &'static str> {
    let mut ids = std::collections::BTreeSet::new();
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        ids.insert(
            part.parse()
                .ok()
                .filter(|id| *id > 0)
                .ok_or("product_ids must be positive integers")?,
        );
    }
    if ids.len() > 100 {
        return Err("product_ids accepts at most 100 ids");
    }
    Ok(ids.into_iter().collect())
}
pub fn signed_change(kind: &str, n: f64, warehouse: i64) -> Result<f64, &'static str> {
    if !matches!(
        kind,
        "purchase" | "sale" | "adjustment" | "return" | "waste"
    ) {
        return Err("Invalid type. Must be one of: purchase, sale, adjustment, return, waste");
    }
    if n == 0. {
        return Err("Change quantity cannot be zero");
    }
    if n < 0. && kind != "adjustment" {
        return Err("Change must be greater than 0 for this type");
    }
    if warehouse < 0 {
        return Err("warehouse_id must be positive");
    }
    Ok(if matches!(kind, "sale" | "waste") {
        -n
    } else {
        n
    })
}

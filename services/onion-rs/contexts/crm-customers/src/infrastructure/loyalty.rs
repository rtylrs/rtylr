use crate::{
    domain::{self, Points, PointsError},
    loyalty::LoyaltyConfig,
};
use sqlx::{MySqlPool, Row};

pub async fn config(pool: &MySqlPool, b: i64) -> sqlx::Result<LoyaltyConfig> {
    let Some(r)=sqlx::query("SELECT id,owner_id,is_enabled,CAST(points_per_currency_unit AS DOUBLE) rate,CAST(currency_per_point AS DOUBLE) worth,bronze_min,silver_min,gold_min,platinum_min,CAST(bronze_discount_pct AS DOUBLE) bronze,CAST(silver_discount_pct AS DOUBLE) silver,CAST(gold_discount_pct AS DOUBLE) gold,CAST(platinum_discount_pct AS DOUBLE) platinum,points_expiry_days,COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') stamp FROM crm_loyalty_config WHERE business_id=?").bind(b).fetch_optional(pool).await? else{return Ok(domain::defaults())};
    let decimal = |k: &str| {
        r.try_get::<Option<f64>, _>(k)
            .map(Option::unwrap_or_default)
    };
    let number = |k: &str| {
        r.try_get::<Option<i64>, _>(k)
            .map(Option::unwrap_or_default)
    };
    Ok(LoyaltyConfig {
        id: r.try_get("id")?,
        owner_id: r.try_get("owner_id")?,
        is_enabled: r
            .try_get::<Option<bool>, _>("is_enabled")?
            .unwrap_or_default(),
        points_per_currency_unit: decimal("rate")?,
        currency_per_point: decimal("worth")?,
        bronze_min: number("bronze_min")?,
        silver_min: number("silver_min")?,
        gold_min: number("gold_min")?,
        platinum_min: number("platinum_min")?,
        bronze_discount_pct: decimal("bronze")?,
        silver_discount_pct: decimal("silver")?,
        gold_discount_pct: decimal("gold")?,
        platinum_discount_pct: decimal("platinum")?,
        points_expiry_days: number("points_expiry_days")?,
        updated_at: r.try_get("stamp")?,
    })
}
pub async fn set_config(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    f: crate::loyalty::UpdateLoyaltyConfigRequest,
) -> sqlx::Result<()> {
    let two = |v: Option<f64>| format!("{:.2}", v.unwrap_or_default());
    sqlx::query("INSERT INTO crm_loyalty_config(owner_id,business_id,is_enabled,points_per_currency_unit,currency_per_point,bronze_min,silver_min,gold_min,platinum_min,bronze_discount_pct,silver_discount_pct,gold_discount_pct,platinum_discount_pct,points_expiry_days)
    VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?) AS incoming ON DUPLICATE KEY UPDATE
    is_enabled=incoming.is_enabled,points_per_currency_unit=incoming.points_per_currency_unit,currency_per_point=incoming.currency_per_point,
    bronze_min=incoming.bronze_min,silver_min=incoming.silver_min,gold_min=incoming.gold_min,platinum_min=incoming.platinum_min,
    bronze_discount_pct=incoming.bronze_discount_pct,silver_discount_pct=incoming.silver_discount_pct,gold_discount_pct=incoming.gold_discount_pct,platinum_discount_pct=incoming.platinum_discount_pct,points_expiry_days=incoming.points_expiry_days")
    .bind(actor).bind(b).bind(f.is_enabled).bind(two(f.points_per_currency_unit)).bind(format!("{:.4}",f.currency_per_point.unwrap_or_default()))
    .bind(f.bronze_min.unwrap_or_default()).bind(f.silver_min.unwrap_or_default()).bind(f.gold_min.unwrap_or_default()).bind(f.platinum_min.unwrap_or_default())
    .bind(two(f.bronze_discount_pct)).bind(two(f.silver_discount_pct)).bind(two(f.gold_discount_pct)).bind(two(f.platinum_discount_pct)).bind(f.points_expiry_days.unwrap_or_default()).execute(pool).await?;
    Ok(())
}
pub(super) async fn note(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: i64,
    kind: &str,
    description: &str,
    metadata: serde_json::Value,
) {
    if sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata) VALUES(?,?,?,?,?,?)").bind(actor).bind(b).bind(id).bind(kind).bind(description).bind(metadata).execute(pool).await.is_err(){
        eprintln!("crm: failed to append customer timeline entry");
    }
}
pub async fn visit(pool: &MySqlPool, b: i64, actor: i64, id: i64, amount: f64) -> sqlx::Result<()> {
    sqlx::query("UPDATE crm_customers SET visit_count=visit_count+1,last_visit_at=NOW(),total_spent=total_spent+? WHERE business_id=? AND id=?").bind(format!("{amount:.2}")).bind(b).bind(id).execute(pool).await?;
    note(
        pool,
        b,
        actor,
        id,
        "visit",
        &format!("Visit recorded (spend: {amount:.2})"),
        serde_json::json!({"amount":amount}),
    )
    .await;
    Ok(())
}
pub async fn apply(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    f: &Points,
    redeem: bool,
    cfg: &LoyaltyConfig,
) -> Result<(), PointsError> {
    let max = i64::from(i32::MAX);
    if !(1..=max).contains(&f.points) {
        return Err(PointsError::Capacity);
    }
    let mut tx = pool.begin().await?;
    let before = sqlx::query_scalar::<_, i64>(
        "SELECT loyalty_points FROM crm_customers WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(b)
    .bind(f.customer_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(PointsError::Missing)?;
    let after = before + if redeem { -f.points } else { f.points };
    if before < 0 || after > max {
        return Err(PointsError::Capacity);
    }
    if after < 0 {
        return Err(PointsError::Insufficient);
    }
    sqlx::query(
        "UPDATE crm_customers SET loyalty_points=?,loyalty_tier=? WHERE business_id=? AND id=?",
    )
    .bind(after)
    .bind(domain::tier(cfg, after))
    .bind(b)
    .bind(f.customer_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO crm_loyalty_transactions(owner_id,business_id,customer_id,type,points,balance_before,balance_after,description,reference_id,reference_type) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(actor).bind(b).bind(f.customer_id).bind(if redeem{"redeem"}else{"earn"}).bind(f.points).bind(before).bind(after).bind(&f.description).bind(f.reference_id).bind(&f.reference_type).execute(&mut *tx).await?;
    tx.commit().await?;
    note(
        pool,
        b,
        actor,
        f.customer_id,
        if redeem { "reward" } else { "award" },
        &f.description,
        serde_json::json!({"points":f.points}),
    )
    .await;
    Ok(())
}

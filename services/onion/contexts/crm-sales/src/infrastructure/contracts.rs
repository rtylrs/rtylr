use super::SalesError;
use crate::domain::contracts::Terms;
use sqlx::{mysql::MySqlRow, MySqlConnection, MySqlPool, Row};
use voxie_contracts::contracts::crm::sales::v1::types::{Contract, ListContractsResponse};

const SELECT:&str="SELECT *,CAST(mrr AS CHAR) monthly,CAST(value AS CHAR) amount,CAST(UNIX_TIMESTAMP(created_at) AS SIGNED) created,CAST(UNIX_TIMESTAMP(updated_at) AS SIGNED) updated FROM crm_contracts WHERE business_id=?";
fn record(row: MySqlRow) -> sqlx::Result<Contract> {
    let date = |key: &str| {
        row.try_get::<Option<chrono::NaiveDate>, _>(key)
            .map(|d| d.map(|v| v.to_string()))
    };
    Ok(Contract {
        id: row.try_get("id")?,
        lead_id: row.try_get("lead_id")?,
        deal_id: row.try_get("deal_id")?,
        plan: row.try_get("plan")?,
        mrr: row.try_get("monthly")?,
        seats: row.try_get("seats")?,
        value: row.try_get("amount")?,
        billing: row.try_get("billing")?,
        start_date: date("start_date")?,
        end_date: date("end_date")?,
        customer_id: row.try_get("customer_id")?,
        signed_at: date("signed_at")?,
        signed_by_name: row
            .try_get::<Option<String>, _>("signed_by_name")?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>("notes")?
            .unwrap_or_default(),
        created_at: row.try_get("created")?,
        updated_at: row.try_get("updated")?,
    })
}
pub async fn latest(c: &mut MySqlConnection, b: i64, deal: i64) -> sqlx::Result<Option<Contract>> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} AND deal_id=? ORDER BY id DESC LIMIT 1"
    )))
    .bind(b)
    .bind(deal)
    .fetch_optional(c)
    .await?
    .map(record)
    .transpose()
}
pub async fn read(c: &mut MySqlConnection, b: i64, id: i64) -> Result<Contract, SalesError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
        .bind(b)
        .bind(id)
        .fetch_optional(c)
        .await?
        .ok_or(SalesError::MissingContract)?;
    Ok(record(row)?)
}
pub async fn list(
    pool: &MySqlPool,
    b: i64,
    signed: Option<bool>,
    limit: i32,
    offset: i32,
) -> Result<ListContractsResponse, SalesError> {
    let filter = match signed {
        None => "",
        Some(true) => " AND signed_at IS NOT NULL",
        Some(false) => " AND signed_at IS NULL",
    };
    let page = format!("{SELECT}{filter} ORDER BY created_at DESC,id DESC LIMIT ? OFFSET ?");
    let count = format!("SELECT COUNT(*) FROM crm_contracts WHERE business_id=?{filter}");
    let (rows, total) = tokio::try_join!(
        sqlx::query(sqlx::AssertSqlSafe(page.as_str()))
            .bind(b)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool),
        sqlx::query_scalar(sqlx::AssertSqlSafe(count.as_str()))
            .bind(b)
            .fetch_one(pool)
    )?;
    Ok(ListContractsResponse {
        contracts: rows.into_iter().map(record).collect::<sqlx::Result<_>>()?,
        total,
        limit,
        offset,
    })
}
pub async fn save(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: Option<i64>,
    terms: Terms,
) -> Result<Contract, SalesError> {
    let mut tx = pool.begin().await?;
    let contract = write(&mut tx, b, actor, id, terms).await?;
    tx.commit().await?;
    Ok(contract)
}
pub async fn write(
    tx: &mut MySqlConnection,
    b: i64,
    actor: i64,
    id: Option<i64>,
    terms: Terms,
) -> Result<Contract, SalesError> {
    let f = terms.fields;
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(if id.is_some() {
        "UPDATE crm_contracts SET "
    } else {
        "INSERT INTO crm_contracts SET "
    });
    if id.is_none() {
        let (lead, customer) = if let Some(deal) = f.deal_id {
            sqlx::query_as::<_, (Option<i64>, Option<i64>)>(
                "SELECT lead_id,customer_id FROM crm_deals WHERE business_id=? AND id=? FOR UPDATE",
            )
            .bind(b)
            .bind(deal)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(SalesError::MissingDeal)?
        } else {
            (None, None)
        };
        q.push("owner_id=")
            .push_bind(actor)
            .push(",closed_by=")
            .push_bind(actor)
            .push(",business_id=")
            .push_bind(b)
            .push(",lead_id=")
            .push_bind(lead)
            .push(",deal_id=")
            .push_bind(f.deal_id)
            .push(",customer_id=")
            .push_bind(f.customer_id.or(customer))
            .push(",");
    }
    q.push("plan=")
        .push_bind(f.plan)
        .push(",mrr=")
        .push_bind(terms.mrr)
        .push(",seats=")
        .push_bind(f.seats)
        .push(",value=")
        .push_bind(f.value)
        .push(",billing=")
        .push_bind(f.billing)
        .push(",start_date=")
        .push_bind(f.start_date)
        .push(",end_date=")
        .push_bind(f.end_date)
        .push(",signed_at=")
        .push_bind(f.signed_at)
        .push(",signed_by_name=NULLIF(")
        .push_bind(f.signed_by_name)
        .push(",''),notes=NULLIF(")
        .push_bind(f.notes)
        .push(",'')");
    if let Some(id) = id {
        q.push(" WHERE business_id=")
            .push_bind(b)
            .push(" AND id=")
            .push_bind(id);
    }
    let result = q.build().execute(&mut *tx).await?;
    let id = match id {
        Some(id) => id,
        None => result
            .last_insert_id()
            .try_into()
            .map_err(|_| SalesError::Storage)?,
    };
    read(tx, b, id).await
}

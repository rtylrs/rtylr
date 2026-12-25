use super::Store;
use crate::bank::*;
use sqlx::{mysql::MySqlRow, Row};
const SELECT:&str="SELECT id,name,COALESCE(institution,''),COALESCE(account_type,''),COALESCE(last_four,''),CAST(COALESCE(balance,0) AS DOUBLE),COALESCE(currency,''),is_primary,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM finance_bank_accounts WHERE business_id=?";
fn bank(r: MySqlRow) -> sqlx::Result<BankAccount> {
    Ok(BankAccount {
        id: r.try_get(0)?,
        name: r.try_get(1)?,
        bank_name: r.try_get(2)?,
        account_type: r.try_get(3)?,
        last_four: r.try_get(4)?,
        balance: r.try_get(5)?,
        currency: r.try_get(6)?,
        is_primary: r.try_get(7)?,
        created_at: r.try_get(8)?,
    })
}
impl Store {
    pub async fn banks(
        &self,
        b: i64,
        f: &ListBankAccountsRequest,
    ) -> sqlx::Result<(Vec<BankAccount>, i32)> {
        let sort = match f.sort_by.trim().to_ascii_lowercase().as_str() {
            "balance" => "balance",
            "currency" => "currency",
            "created_at" | "createdat" => "created_at",
            "institution" | "bank_name" => "institution",
            "account_type" => "account_type",
            _ => "name",
        };
        let dir = if f.sort_dir.trim().eq_ignore_ascii_case("desc") {
            "DESC"
        } else {
            "ASC"
        };
        let sql = format!("{SELECT} ORDER BY {sort} {dir},id {dir} LIMIT ? OFFSET ?");
        let (total, rows) = tokio::try_join!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM finance_bank_accounts WHERE business_id=?"
            )
            .bind(b)
            .fetch_one(&self.0),
            sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(b)
                .bind(f.limit)
                .bind(i64::from(f.page - 1) * i64::from(f.limit))
                .fetch_all(&self.0),
        )?;
        Ok((
            rows.into_iter().map(bank).collect::<sqlx::Result<_>>()?,
            total.min(i32::MAX.into()) as i32,
        ))
    }
    pub async fn bank(&self, b: i64, id: i64) -> sqlx::Result<BankAccount> {
        bank(
            sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
                .bind(b)
                .bind(id)
                .fetch_one(&self.0)
                .await?,
        )
    }
    pub async fn add_bank(&self, b: i64, f: &BankAccount, cents: i64) -> sqlx::Result<i64> {
        let r=sqlx::query("INSERT INTO finance_bank_accounts(owner_id,business_id,name,institution,account_type,last_four,balance,currency,is_primary,is_connected) VALUES(?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),?,COALESCE(NULLIF(?,''),'USD'),?,TRUE)").bind(b).bind(b).bind(&f.name).bind(&f.bank_name).bind(&f.account_type).bind(&f.last_four).bind(onion_platform::money::format_cents(cents)).bind(&f.currency).bind(f.is_primary).execute(&self.0).await?;
        Ok(r.last_insert_id() as i64)
    }
}

use crate::{domain, wire::*};
use sqlx::{MySqlPool, Row};
pub struct Store(pub MySqlPool);
mod bank;
pub mod customer_money;
pub mod expense_review;
mod feeds;
mod journal;
mod postings;
pub mod register;
mod register_void;
pub mod stock_use;
impl Store {
    pub async fn list(&self, b: i64, limit: i64, offset: i64) -> sqlx::Result<Vec<Account>> {
        sqlx::query("SELECT a.id,a.owner_id,a.name,COALESCE(a.code,'') code,a.type,COALESCE(a.currency,'') currency,CAST(COALESCE(a.balance,0) AS DOUBLE) opening,a.is_active,COALESCE(DATE_FORMAT(a.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') created,CAST(COALESCE(p.debit,0)-COALESCE(p.credit,0) AS DOUBLE) net
        FROM finance_accounts a LEFT JOIN (SELECT l.account_id,SUM(CAST(l.debit AS DECIMAL(18,3))) debit,SUM(CAST(l.credit AS DECIMAL(18,3))) credit FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id=? AND e.status='posted' GROUP BY l.account_id) p ON p.account_id=a.id WHERE a.business_id=? ORDER BY a.type,a.code,a.name,a.id LIMIT ? OFFSET ?")
        .bind(b).bind(b).bind(limit).bind(offset).fetch_all(&self.0).await?.into_iter().map(|r|{
            let kind:String=r.try_get("type")?;
            let balance=r.try_get("opening")?;
            Ok(Account{id:r.try_get("id")?,owner_id:r.try_get("owner_id")?,name:r.try_get("name")?,code:r.try_get("code")?,current_balance:domain::current(&kind,balance,r.try_get("net")?),r#type:kind,currency:r.try_get("currency")?,balance,is_active:r.try_get::<Option<bool>,_>("is_active")?.unwrap_or_default(),created_at:r.try_get("created")?})
        }).collect()
    }
    pub async fn chart(&self, b: i64) -> sqlx::Result<Vec<ChartOfAccountsNode>> {
        let rows=sqlx::query_as::<_,(i64,String,Option<String>,Option<i64>,String)>("SELECT id,name,code,parent_id,type FROM finance_accounts WHERE business_id=? ORDER BY type,code,name,id LIMIT 1000").bind(b).fetch_all(&self.0).await?;
        Ok(domain::tree(
            rows.into_iter()
                .map(|(id, name, code, parent, kind)| {
                    (
                        ChartOfAccountsNode {
                            id,
                            name,
                            code: code.unwrap_or_default(),
                            r#type: kind,
                            children: vec![],
                        },
                        parent.unwrap_or_default(),
                    )
                })
                .collect(),
        ))
    }
    pub async fn save(&self, b: i64, id: Option<i64>, f: UpdateAccountBody) -> sqlx::Result<i64> {
        let currency = if f.currency.is_empty() {
            "USD"
        } else {
            &f.currency
        };
        let balance = format!("{:.2}", f.balance);
        let code = f.code.trim();
        let name = f.name.trim();
        let kind = f.r#type.trim();
        let fields = "name=?,code=NULLIF(?,''),type=?,currency=?,balance=?,is_active=?";
        let sql = if id.is_some() {
            format!("UPDATE finance_accounts SET {fields} WHERE business_id=? AND id=? AND NOT (BINARY name<=>BINARY ? AND BINARY code<=>BINARY NULLIF(?,'') AND BINARY type<=>BINARY ? AND BINARY currency<=>BINARY ? AND balance<=>? AND is_active<=>?)")
        } else {
            format!("INSERT INTO finance_accounts SET {fields},business_id=?,owner_id=?")
        };
        let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(name)
            .bind(code)
            .bind(kind)
            .bind(currency)
            .bind(&balance)
            .bind(f.is_active)
            .bind(b)
            .bind(id.unwrap_or(b));
        if id.is_some() {
            q = q
                .bind(name)
                .bind(code)
                .bind(kind)
                .bind(currency)
                .bind(balance.clone())
                .bind(f.is_active)
        }
        let r = q.execute(&self.0).await?;
        if r.rows_affected() == 0 {
            return Err(sqlx::Error::RowNotFound);
        }
        Ok(id.unwrap_or(r.last_insert_id() as i64))
    }
    pub async fn delete(&self, b: i64, id: i64) -> sqlx::Result<()> {
        if sqlx::query("DELETE FROM finance_accounts WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&self.0)
            .await?
            .rows_affected()
            == 0
        {
            return Err(sqlx::Error::RowNotFound);
        }
        Ok(())
    }
}

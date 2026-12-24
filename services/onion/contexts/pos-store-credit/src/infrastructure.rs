use crate::domain::{Accounts, Entry, Error, Position};
use chrono::{NaiveDate, NaiveDateTime};
use onion_pos_sessions::domain::CurrencyAmount;
use sqlx::{MySqlPool, Row};
use voxie_contracts::contracts::pos::customer_statement::v1::types::StatementLine;

pub struct Ledger(pub MySqlPool);
mod deposits;
pub mod facts;
#[cfg(test)]
mod tests;
impl From<sqlx::Error> for Error {
    fn from(_error: sqlx::Error) -> Self {
        #[cfg(test)]
        eprintln!("statement query: {_error:?}");
        Self::Storage
    }
}
impl Ledger {
    pub async fn contact(&self, b: i64, c: i64) -> Result<(String, String), Error> {
        let (name,phone):(String,String)=sqlx::query_as("SELECT CONCAT(COALESCE(first_name,''),' ',COALESCE(last_name,'')),COALESCE(phone,'') FROM crm_customers WHERE business_id=? AND id=?")
            .bind(b).bind(c).fetch_optional(&self.0).await?.ok_or(Error::Missing)?;
        Ok((name.trim().into(), phone.trim().into()))
    }
    pub async fn accounts(
        &self,
        b: i64,
        c: i64,
        from: NaiveDate,
        last: NaiveDate,
    ) -> Result<Accounts, Error> {
        let rows = sqlx::query(include_str!("accounts.sql"))
            .bind(b)
            .bind(c)
            .bind(b)
            .bind(c)
            .bind(from)
            .bind(from)
            .bind(from)
            .bind(b)
            .bind(c)
            .bind(from)
            .bind(last)
            .bind(from)
            .bind(last)
            .bind(from)
            .bind(last.succ_opt().ok_or(Error::Period)?)
            .fetch_all(&self.0)
            .await?;
        let mut accounts = Accounts::new();
        let mut counts = [0; 4];
        for r in rows {
            let src = r.try_get::<i64, _>("src")? as usize;
            let code = r.try_get::<String, _>("code")?.trim().to_ascii_uppercase();
            let a = accounts.entry(code).or_default();
            let amount = |key: &str| {
                CurrencyAmount::parse(&r.try_get::<String, _>(key)?)
                    .map(|v| v.0)
                    .map_err(|_| Error::Storage)
            };
            if src == 0 {
                let credit = r.try_get::<i64, _>("credit")? != 0;
                for (p, k) in [
                    (&mut a.opening, "opening"),
                    (&mut a.recorded, "recorded"),
                    (&mut a.kept, "kept"),
                ] {
                    let target = if credit { &mut p.credit } else { &mut p.owed };
                    *target = target.checked_add(amount(k)?).ok_or(Error::Storage)?;
                }
                continue;
            }
            counts[src] += 1;
            if counts[src] > 500 {
                return Err(Error::TooLong);
            }
            let text = |key: &str| {
                r.try_get::<Option<String>, _>(key)
                    .map(Option::unwrap_or_default)
            };
            let mut group = text("ref")?;
            let mut number = text("num")?;
            if src == 2 {
                if group.starts_with("pos-register-") {
                    number.clear()
                } else {
                    group.clear()
                }
            }
            let value = amount("delta")?;
            let delta = if src == 3 {
                Position {
                    owed: 0,
                    credit: value,
                }
            } else {
                Position {
                    owed: value,
                    credit: 0,
                }
            };
            a.entries.push(Entry {
                day: r.try_get("day_of")?,
                recorded: r
                    .try_get::<Option<NaiveDateTime>, _>("recorded_at")?
                    .unwrap_or(NaiveDateTime::MIN),
                group,
                delta,
                line: StatementLine {
                    kind: text("kind")?,
                    number,
                    cancelled: r.try_get::<i64, _>("cancelled")? != 0,
                    method: text("method")?,
                    ..Default::default()
                },
            });
        }
        Ok(accounts)
    }
}

use super::Ledger;
use crate::domain::{Deposit, DepositError, Receipt};
use onion_pos_sessions::domain::{minor_units, CurrencyAmount};
use sqlx::Row;

impl From<sqlx::Error> for DepositError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
impl Ledger {
    pub async fn apply_register_entry(
        &self,
        b: i64,
        entry: i64,
    ) -> Result<Option<Receipt>, DepositError> {
        use onion_finance_quotes::infrastructure::pos::payment::{apply, Payment};
        let row=sqlx::query("SELECT type,customer_id,branch_id,recorded_by_user_id,currency,CAST(amount AS CHAR) amount,payment_method,DATE(COALESCE(occurred_at,created_at)) paid_on
            FROM pos_cash_movements WHERE business_id=? AND id=?").bind(b).bind(entry).fetch_one(&self.0).await?;
        let kind: &str = row.try_get("type")?;
        if !matches!(kind, "customer_deposit" | "customer_payment") {
            return Ok(None);
        }
        let customer = row.try_get("customer_id")?;
        let currency = row.try_get("currency")?;
        let reference = format!("pos-register-{entry}");
        let mut amount: String = row.try_get("amount")?;
        let mut note = "";
        if kind == "customer_payment" {
            if sqlx::query(
                "SELECT id FROM pos_store_credit_transactions WHERE business_id=? AND client_ref=?",
            )
            .bind(b)
            .bind(&reference)
            .fetch_optional(&self.0)
            .await?
            .is_some()
            {
                return Ok(None);
            }
            let value = CurrencyAmount::parse(&amount).map_err(|_| DepositError::Invalid)?;
            if !value.fits(2) {
                return Err(DepositError::Invalid);
            }
            let mut conn = self.0.acquire().await?;
            // Cash reaches this location's drawer in the journal only while
            // the business posts its Register there.
            let location =
                if onion_platform::feature_flags::register_enabled(&mut conn, b, 0).await? {
                    row.try_get("branch_id")?
                } else {
                    0
                };
            drop(conn);
            let left = apply(
                &self.0,
                Payment {
                    business: b,
                    customer,
                    cents: value.to_cents(),
                    currency,
                    method: row.try_get("payment_method")?,
                    reference: &reference,
                    day: row.try_get("paid_on")?,
                    location,
                },
            )
            .await?;
            if left == 0 {
                return Ok(None);
            }
            amount = onion_platform::money::format_cents(left);
            note = "Left over from a tab payment";
        }
        self.deposit(
            b,
            Deposit {
                customer,
                currency,
                amount: &amount,
                reference: &reference,
                register_entry: entry,
                location: row.try_get("branch_id")?,
                recorded_by: row
                    .try_get::<Option<i64>, _>("recorded_by_user_id")?
                    .unwrap_or_default(),
                note,
            },
        )
        .await
        .map(Some)
    }
    pub async fn deposit(&self, b: i64, input: Deposit<'_>) -> Result<Receipt, DepositError> {
        let amount = input.validate()?;
        let c = input.customer;
        let code = input.currency.trim().to_ascii_uppercase();
        let minor = minor_units(&code);
        let reference = input.reference.trim();
        let mut tx = self.0.begin().await?;
        if sqlx::query("SELECT id FROM crm_customers WHERE business_id=? AND id=? FOR SHARE")
            .bind(b)
            .bind(c)
            .fetch_optional(&mut *tx)
            .await?
            .is_none()
        {
            return Err(DepositError::Missing);
        }
        sqlx::query("INSERT INTO pos_store_credit (business_id,customer_id,currency,balance) VALUES(?,?,?,0) ON DUPLICATE KEY UPDATE id=id")
            .bind(b).bind(c).bind(&code).execute(&mut *tx).await?;
        let raw:String=sqlx::query_scalar("SELECT CAST(balance AS CHAR) FROM pos_store_credit WHERE business_id=? AND customer_id=? AND currency=? FOR UPDATE")
            .bind(b).bind(c).bind(&code).fetch_one(&mut *tx).await?;
        let parse = |s: &str| CurrencyAmount::parse(s).map_err(|_| DepositError::Storage);
        let balance = parse(&raw)?;
        if let Some(row)=sqlx::query("SELECT id,customer_id,type,currency,CAST(amount AS CHAR) amount,CAST(balance_after AS CHAR) balance_after,order_id,reverses_id
            FROM pos_store_credit_transactions WHERE business_id=? AND client_ref=?")
            .bind(b).bind(reference).fetch_optional(&mut *tx).await?{
            if row.try_get::<i64,_>("customer_id")?!=c||row.try_get::<String,_>("currency")?!=code||
                row.try_get::<String,_>("type")?!="deposit"||parse(&row.try_get::<String,_>("amount")?)?.0!=amount.0||
                row.try_get::<Option<i64>,_>("order_id")?.unwrap_or_default()!=0||row.try_get::<Option<i64>,_>("reverses_id")?.unwrap_or_default()!=0{
                return Err(DepositError::ReferenceReused)
            }
            return Ok(Receipt{transaction_id:row.try_get("id")?,currency:code,amount:amount.format(minor),balance:parse(&row.try_get::<String,_>("balance_after")?)?.format(minor)})
        }
        let after = CurrencyAmount(
            balance
                .0
                .checked_add(amount.0)
                .ok_or(DepositError::Storage)?,
        );
        let inserted=sqlx::query("INSERT INTO pos_store_credit_transactions
            (business_id,customer_id,type,currency,amount,balance_after,client_ref,register_entry_id,location_id,created_by,note)
            VALUES(?,?,'deposit',?,?,?,?,NULLIF(?,0),NULLIF(?,0),NULLIF(?,0),NULLIF(?,''))")
            .bind(b).bind(c).bind(&code).bind(amount.string()).bind(after.string()).bind(reference)
            .bind(input.register_entry).bind(input.location).bind(input.recorded_by).bind(input.note.trim()).execute(&mut *tx).await?;
        let transaction_id =
            i64::try_from(inserted.last_insert_id()).map_err(|_| DepositError::Storage)?;
        super::facts::record_fact(&mut tx, b, transaction_id).await?;
        sqlx::query("UPDATE pos_store_credit SET balance=? WHERE business_id=? AND customer_id=? AND currency=?")
            .bind(after.string()).bind(b).bind(c).bind(&code).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(Receipt {
            transaction_id,
            currency: code,
            amount: amount.format(minor),
            balance: after.format(minor),
        })
    }
}

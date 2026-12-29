use crate::{
    domain::{Range, ZERO},
    report::*,
    tax,
};
use onion_platform::money::{format_cents, CurrencyAmount};
use sqlx::{MySqlPool, Row};
pub struct Store(pub MySqlPool);
mod dashboard;
mod statements;
impl Store {
    pub async fn project_invoices(
        &self,
        b: i64,
        id: i64,
    ) -> sqlx::Result<(i64, i64, i64, i64, i64, i64)> {
        sqlx::query_as("SELECT COUNT(*),CAST(COALESCE(SUM(total),0)*100 AS SIGNED),CAST(COALESCE(SUM(amount_paid),0)*100 AS SIGNED),
            CAST(COALESCE(SUM(IF(outstanding,amount_due,0)),0)*100 AS SIGNED),
            CAST(COALESCE(SUM(IF(outstanding AND late,amount_due,0)),0)*100 AS SIGNED),
            COUNT(IF(outstanding AND late,1,NULL)) FROM (
                SELECT total,amount_paid,amount_due,status IN ('sent','viewed','partial','overdue') AND amount_due>0 outstanding,
                status='overdue' OR due_date<CURDATE() late FROM finance_invoices
                WHERE business_id=? AND project_id=? AND status NOT IN ('draft','cancelled','void')) invoices").bind(b).bind(id).fetch_one(&self.0).await
    }
    pub async fn categories(&self, b: i64) -> sqlx::Result<Vec<ExpenseCategoryDetail>> {
        sqlx::query_as::<_,(i64,i64,String,String,String,Option<String>)>("SELECT id,owner_id,name,COALESCE(color,''),COALESCE(icon,''),DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM finance_expense_categories WHERE business_id=? ORDER BY name LIMIT 200").bind(b).fetch_all(&self.0).await.map(|rows|rows.into_iter().map(|(id,owner_id,name,color,icon,created)|ExpenseCategoryDetail{id,owner_id,name,color,icon,created_at:created.unwrap_or_else(||ZERO.into())}).collect())
    }
    pub async fn taxes(&self, b: i64) -> sqlx::Result<Vec<TaxConfig>> {
        let rows=sqlx::query_as::<_,(i64,i64,String,f64,String,Option<bool>)>("SELECT id,owner_id,name,CAST(rate AS DOUBLE),COALESCE(type,'vat'),is_default AND COALESCE(is_active,TRUE) FROM finance_tax_config WHERE business_id=? ORDER BY is_default DESC,name LIMIT 200").bind(b).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(|(id, owner_id, name, rate, kind, default)| TaxConfig {
                id,
                owner_id,
                name,
                rate,
                r#type: kind,
                is_default: default.unwrap_or_default(),
                ..Default::default()
            })
            .collect())
    }
    /// Adds a rate. A rate added as the default takes over from the current one,
    /// so the business keeps exactly one default.
    pub async fn create_tax(&self, b: i64, f: CreateTaxConfigRequest) -> sqlx::Result<TaxConfig> {
        let mut tx = self.0.begin().await?;
        // Every rate belongs to a business that exists; the table has no
        // foreign key to refuse one that does not.
        lock_business(&mut tx, b).await?;
        if f.is_default {
            clear_default(&mut tx, b).await?;
        }
        let id=sqlx::query("INSERT INTO finance_tax_config(owner_id,business_id,name,rate,type,is_default,is_active) VALUES(?,?,?,?,?,?,TRUE)").bind(b).bind(b).bind(&f.name).bind(format!("{:.2}",f.rate)).bind(&f.r#type).bind(f.is_default).execute(&mut *tx).await?.last_insert_id() as i64;
        tx.commit().await?;
        Ok(TaxConfig {
            id,
            owner_id: b,
            name: f.name,
            rate: f.rate,
            r#type: f.r#type,
            is_default: f.is_default,
            ..Default::default()
        })
    }
    /// Makes one of the business's rates the default new invoice lines start
    /// with, and active, so Finance settings reads it. None when the business
    /// has no rate with this id.
    pub async fn set_default_tax(&self, b: i64, id: i64) -> sqlx::Result<Option<TaxConfig>> {
        let mut tx = self.0.begin().await?;
        lock_business(&mut tx, b).await?;
        let row = sqlx::query_as::<_, (i64, i64, String, f64, String)>(
            "SELECT id,owner_id,name,CAST(rate AS DOUBLE),COALESCE(type,'vat') \
             FROM finance_tax_config WHERE id=? AND business_id=? FOR UPDATE",
        )
        .bind(id)
        .bind(b)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((id, owner_id, name, rate, kind)) = row else {
            return Ok(None);
        };
        clear_default(&mut tx, b).await?;
        sqlx::query("UPDATE finance_tax_config SET is_default=TRUE,is_active=TRUE WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(TaxConfig {
            id,
            owner_id,
            name,
            rate,
            r#type: kind,
            is_default: true,
            ..Default::default()
        }))
    }
    pub async fn default_tax(&self, b: i64) -> sqlx::Result<tax::TaxConfig> {
        let r=sqlx::query("SELECT id,owner_id,name,CAST(rate AS DOUBLE),is_inclusive,is_active,DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ') FROM finance_tax_config WHERE business_id=? AND is_default=TRUE ORDER BY id LIMIT 1").bind(b).fetch_one(&self.0).await?;
        Ok(tax::TaxConfig {
            id: r.try_get(0)?,
            owner_id: r.try_get(1)?,
            tax_name: r.try_get(2)?,
            tax_rate: r.try_get(3)?,
            is_inclusive: r.try_get::<Option<bool>, _>(4)?.unwrap_or_default(),
            is_active: r.try_get::<Option<bool>, _>(5)?.unwrap_or_default(),
            created_at: r
                .try_get::<Option<String>, _>(6)?
                .unwrap_or_else(|| ZERO.into()),
            updated_at: ZERO.into(),
        })
    }
    pub async fn replace(
        &self,
        b: i64,
        actor: i64,
        f: tax::UpdateTaxConfigRequest,
    ) -> sqlx::Result<()> {
        let mut tx = self.0.begin().await?;
        lock_business(&mut tx, b).await?;
        clear_default(&mut tx, b).await?;
        sqlx::query("INSERT INTO finance_tax_config(owner_id,business_id,name,rate,type,is_default,is_active,is_inclusive) VALUES(?,?,?,?,'vat',TRUE,?,?) ON DUPLICATE KEY UPDATE name=VALUES(name),rate=VALUES(rate),is_default=TRUE,is_active=VALUES(is_active),is_inclusive=VALUES(is_inclusive)").bind(actor).bind(b).bind(f.tax_name).bind(format_cents((f.tax_rate*100.).round() as i64)).bind(f.is_active).bind(f.is_inclusive).execute(&mut *tx).await?;
        tx.commit().await
    }
    pub async fn lifetime(&self, b: i64) -> sqlx::Result<tax::GetPLReportResponse> {
        let (sales,costs)=sqlx::query_as::<_,(String,String)>("SELECT CAST((SELECT COALESCE(SUM(total),0) FROM finance_invoices WHERE business_id=? AND status='paid') AS CHAR),CAST((SELECT COALESCE(SUM(amount),0) FROM finance_expenses WHERE business_id=? AND status='approved') AS CHAR)").bind(b).bind(b).fetch_one(&self.0).await?;
        let read = |raw: &str| {
            CurrencyAmount::from_column(raw).map_err(|error| sqlx::Error::Decode(error.into()))
        };
        let (revenue, expenses) = (read(&sales)?, read(&costs)?);
        let profit = CurrencyAmount(revenue.0.saturating_sub(expenses.0)).float64();
        Ok(tax::GetPLReportResponse {
            total_revenue: revenue.float64(),
            total_expenses: expenses.float64(),
            gross_profit: profit,
            net_profit: profit,
        })
    }
    pub async fn tax_report(&self, b: i64, r: Range) -> sqlx::Result<GetTaxReportResponse> {
        let (tax_collected,tax_owed)=sqlx::query_as::<_,(f64,f64)>("SELECT CAST((SELECT COALESCE(SUM(tax_amount),0) FROM finance_invoices WHERE business_id=? AND status='paid' AND paid_date IS NOT NULL AND reporting_date BETWEEN ? AND ?) AS DOUBLE),CAST((SELECT COALESCE(SUM(tax_amount),0) FROM finance_expenses WHERE business_id=? AND status='approved' AND is_tax_deductible AND expense_date BETWEEN ? AND ?) AS DOUBLE)").bind(b).bind(r.start).bind(r.end).bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await?;
        Ok(GetTaxReportResponse {
            period: r.period,
            tax_collected,
            tax_owed,
        })
    }
    pub async fn pl(&self, b: i64, r: Range) -> sqlx::Result<GetPLReportResponse> {
        // reporting_date equals paid_date whenever it is set, and is the indexed one.
        let revenue = async {
            sqlx::query_scalar::<_,f64>("SELECT CAST(COALESCE(SUM(total),0) AS DOUBLE) FROM finance_invoices WHERE business_id=? AND status='paid' AND paid_date IS NOT NULL AND reporting_date BETWEEN ? AND ?").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await
        };
        let expenses = async {
            sqlx::query_as::<_,(f64,f64,i64)>("SELECT CAST(COALESCE(SUM(IF(status='approved',amount,0)),0) AS DOUBLE),CAST(COALESCE(SUM(CASE WHEN status='pending' THEN CASE WHEN source_type IS NOT NULL AND currency=original_currency THEN 0 ELSE amount END ELSE 0 END),0) AS DOUBLE),COUNT(IF(status='pending',1,NULL)) FROM finance_expenses WHERE business_id=? AND expense_date BETWEEN ? AND ?").bind(b).bind(r.start).bind(r.end).fetch_one(&self.0).await
        };
        let categories = async {
            sqlx::query_as::<_,(Option<i64>,String,String,f64)>("SELECT e.category_id,COALESCE(c.name,''),COALESCE(c.color,''),CAST(SUM(e.amount) AS DOUBLE) total FROM finance_expenses e LEFT JOIN finance_expense_categories c ON c.id=e.category_id AND c.business_id=e.business_id WHERE e.business_id=? AND e.status='approved' AND e.expense_date BETWEEN ? AND ? GROUP BY e.category_id,c.name,c.color ORDER BY total DESC").bind(b).bind(r.start).bind(r.end).fetch_all(&self.0).await
        };
        let (revenue, (operating_expenses, pending_expenses, pending_expense_count), categories) =
            tokio::try_join!(revenue, expenses, categories)?;
        let expenses_by_category = categories
            .into_iter()
            .map(|(category_id, name, color, amount)| PLCategoryTotal {
                category_id,
                name,
                color,
                amount,
            })
            .collect();
        let net_profit = revenue - operating_expenses;
        Ok(GetPLReportResponse {
            period: r.period,
            revenue,
            cogs: 0.,
            gross_profit: revenue,
            operating_expenses,
            net_profit,
            margin_pct: if revenue > 0. {
                net_profit / revenue * 100.
            } else {
                0.
            },
            expenses_by_category,
            pending_expenses,
            pending_expense_count,
        })
    }
}

/// Changes to the default rate start by locking the business's row, so two of
/// them run one after the other: locking only the rate rows lets them deadlock,
/// or both commit a default when the business has no rate yet. A business
/// with no row has nothing to lock, so it is not found.
async fn lock_business(tx: &mut sqlx::MySqlConnection, b: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT id FROM businesses WHERE id=? FOR UPDATE")
        .bind(b)
        .fetch_optional(&mut *tx)
        .await?
        .map(|_| ())
        .ok_or(sqlx::Error::RowNotFound)
}

async fn clear_default(tx: &mut sqlx::MySqlConnection, b: i64) -> sqlx::Result<()> {
    // All writers lock the business before this first consistent read. A range
    // UPDATE would lock even an empty index gap shared by adjacent businesses,
    // deadlocking when both insert their first rate.
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM finance_tax_config WHERE business_id=? AND is_default=TRUE ORDER BY id",
    )
    .bind(b)
    .fetch_all(&mut *tx)
    .await?;
    for id in ids {
        sqlx::query("UPDATE finance_tax_config SET is_default=FALSE WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn first_defaults_in_neighboring_businesses_can_overlap() {
    let _guard = TAX_FIXTURE.lock().await;
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "DELETE FROM businesses WHERE id IN (93207,93208);
        INSERT INTO businesses(id,name,owner_id,currency,is_active) VALUES
        (93207,'Tax test 93207',93207,'USD',TRUE),(93208,'Tax test 93208',93208,'USD',TRUE)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut left = pool.begin().await.unwrap();
    let mut right = pool.begin().await.unwrap();
    for (tx, b) in [(&mut left, 93207), (&mut right, 93208)] {
        lock_business(tx, b).await.unwrap();
        clear_default(tx, b).await.unwrap();
    }
    async fn insert(tx: &mut sqlx::MySqlConnection, b: i64) {
        sqlx::query("INSERT INTO finance_tax_config(owner_id,business_id,name,rate,type,is_default,is_active) VALUES(?,?,'VAT',1,'vat',TRUE,TRUE)")
            .bind(b).bind(b).execute(tx).await.unwrap();
    }
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(insert(&mut left, 93207), insert(&mut right, 93208));
    })
    .await
    .unwrap();
    left.rollback().await.unwrap();
    right.rollback().await.unwrap();
}

// Fixture cleanup may scan the whole table. Keep it away from other tests'
// transactions while preserving concurrent requests within each test.
#[cfg(test)]
pub(crate) static TAX_FIXTURE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

mod waste;
use super::Store;
use crate::{
    domain::{
        register::{Bucket, Window},
        Ranking,
    },
    register::*,
};
use onion_pos_sessions::domain::CurrencyAmount as Money;
use sqlx::Row;
impl Store {
    pub async fn drawers(
        &self,
        b: i64,
        w: Window,
        p: Ranking,
    ) -> sqlx::Result<GetDrawerDifferencesReportResponse> {
        let open = async {
            sqlx::query_scalar("SELECT COUNT(*) FROM pos_sessions WHERE business_id=? AND (status='open' OR closed_at IS NULL) AND opened_at>=? AND opened_at<? AND (? IS NULL OR location_id=?)").bind(b).bind(w.start).bind(w.end).bind(w.location).bind(w.location).fetch_one(&self.0).await
        };
        // A close-count row suppresses the legacy session total even when it was left uncounted.
        let rows = async {
            sqlx::query("SELECT s.id,pu.id,pu.user_id,COALESCE(pu.name,''),u.id,COALESCE(NULLIF(TRIM(u.full_name),''),TRIM(u.email),''),
            UPPER(COALESCE(NULLIF(TRIM(cc.currency),''),NULLIF(TRIM(l.currency),''),?)),cc.session_id,
            CAST(CAST(CASE WHEN cc.session_id IS NULL THEN COALESCE(s.cash_difference,s.closing_cash-s.expected_cash)
                WHEN cc.counted IS NOT NULL THEN COALESCE(cc.difference,cc.counted-cc.expected) END AS DECIMAL(19,3)) AS CHAR)
            FROM pos_sessions s JOIN businesses b ON b.id=s.business_id
            LEFT JOIN pos_session_close_counts cc ON cc.business_id=s.business_id AND cc.session_id=s.id
            LEFT JOIN pos_locations l ON l.business_id=s.business_id AND l.id=s.location_id
            LEFT JOIN pos_users pu ON pu.business_id=s.business_id AND pu.id=s.pos_user_id
            LEFT JOIN users u ON u.id=IF(pu.id IS NULL,s.staff_id,pu.user_id) AND
                (b.owner_id=u.id OR u.business_id=b.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id))
            WHERE s.business_id=? AND s.status='closed' AND s.closed_at>=? AND s.closed_at<? AND (? IS NULL OR s.location_id=?)
            ORDER BY cc.session_id IS NULL,s.id,7").bind(&w.base).bind(b).bind(w.start).bind(w.end).bind(w.location).bind(w.location).fetch_all(&self.0).await
        };
        let (open, rows) = tokio::try_join!(open, rows)?;
        let mut result = crate::domain::register::Drawers::default();
        for r in rows {
            let pos = r.try_get::<Option<i64>, _>(1)?;
            let account = r.try_get::<Option<i64>, _>(2)?.filter(|v| *v > 0);
            let mut name = r.try_get::<&str, _>(3)?.trim().to_owned();
            if name.is_empty() {
                name = r.try_get(5)?
            }
            let key = match (pos, account) {
                (Some(_), Some(id)) => format!("user:{id}"),
                (Some(id), None) => format!("pos_user:{id}"),
                _ if !name.is_empty() => format!("user:{}", r.try_get::<i64, _>(4)?),
                _ => "unassigned".into(),
            };
            let amount = r
                .try_get::<Option<&str>, _>(8)?
                .map(Money::parse)
                .transpose()
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            result.record(
                r.try_get(0)?,
                key,
                name,
                r.try_get(6)?,
                amount,
                r.try_get::<Option<i64>, _>(7)?.is_some(),
            );
        }
        Ok(result.finish(w, p, open))
    }
    pub async fn register_access(&self, b: i64, user: i64) -> sqlx::Result<bool> {
        let mut conn = self.0.acquire().await?;
        onion_platform::feature_flags::register_enabled(&mut conn, b, user).await
    }
    pub async fn locations(
        &self,
        b: i64,
        p: Ranking,
    ) -> sqlx::Result<ListRegisterLocationsResponse> {
        let count = sqlx::query_scalar("SELECT COUNT(*) FROM pos_locations WHERE business_id=?")
            .bind(b)
            .fetch_one(&self.0);
        let locations=sqlx::query_as::<_,(i64,String,i64,String)>("SELECT id,name,CAST(COALESCE(is_active,1) AS SIGNED),COALESCE(currency,'') FROM pos_locations WHERE business_id=? ORDER BY name,id LIMIT ? OFFSET ?").bind(b).bind(p.limit).bind(p.offset()).fetch_all(&self.0);
        let (count, locations) = tokio::try_join!(count, locations)?;
        let locations = locations
            .into_iter()
            .map(|(id, name, active, currency)| RegisterLocation {
                id,
                name,
                is_active: active != 0,
                currency,
            })
            .collect();
        Ok(ListRegisterLocationsResponse {
            locations,
            pagination: Some(Box::new(p.pagination(count))),
        })
    }
    pub async fn preferences(
        &self,
        b: i64,
        location: Option<i64>,
    ) -> sqlx::Result<Option<(String, String)>> {
        if let Some(id) = location {
            if sqlx::query("SELECT 1 FROM pos_locations WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .fetch_optional(&self.0)
                .await?
                .is_none()
            {
                return Ok(None);
            }
        }
        sqlx::query_as("SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD'),COALESCE(NULLIF(TRIM(timezone),''),'UTC') FROM businesses WHERE id=? AND is_active=TRUE").bind(b).fetch_one(&self.0).await.map(Some)
    }
    pub async fn cash_buckets(&self, b: i64, w: &Window, group: &str) -> sqlx::Result<Vec<Bucket>> {
        let (key,label,join)=match group{
            "category"=>("CAST(c.id AS CHAR)","TRIM(c.name)","LEFT JOIN finance_expense_categories c ON c.business_id=m.business_id AND c.id=m.category_id"),
            "supplier"=>("CAST(c.id AS CHAR)","TRIM(c.name)","LEFT JOIN erp_suppliers c ON c.business_id=m.business_id AND c.id=m.supplier_id"),
            "location"=>("CAST(l.id AS CHAR)","l.name",""),
            _=>("LOWER(TRIM(m.type))","LOWER(TRIM(m.type))","")
        };
        let sql=format!("SELECT COALESCE({key},'') k,COALESCE({label},'') label,
            UPPER(COALESCE(NULLIF(TRIM(m.currency),''),TRIM(l.currency),'')) curr,
            IF(m.base_amount IS NULL,'',UPPER(TRIM(COALESCE(m.base_currency,'')))) bc,
            COUNT(*),COUNT(IF(m.base_amount IS NULL,1,NULL)),
            CAST(CAST(COALESCE(SUM(m.amount),0) AS DECIMAL(19,3)) AS CHAR),
            CAST(CAST(COALESCE(SUM(m.base_amount),0) AS DECIMAL(19,3)) AS CHAR)
            FROM pos_cash_movements m LEFT JOIN pos_locations l ON l.business_id=m.business_id AND l.id=m.branch_id {join}
            WHERE m.business_id=? AND (? IS NULL OR m.branch_id=?)
            AND ((m.occurred_at>=? AND m.occurred_at<?) OR (m.occurred_at IS NULL AND m.created_at>=? AND m.created_at<?))
            AND ((m.from_place IN ('drawer','safe') AND m.to_place IN ('outside','payable')) OR (m.to_place='' AND m.type='cash_out'))
            AND m.type NOT IN ('drop','cash_in','swap_out','swap_in','customer_payment','customer_deposit','adjustment','void')
            AND m.review_status NOT IN ('voided','rejected','settled')
            AND NOT EXISTS (SELECT 1 FROM pos_cash_movements v WHERE v.business_id=m.business_id AND v.void_of_id=m.id) GROUP BY k,label,curr,bc");
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(b)
            .bind(w.location)
            .bind(w.location)
            .bind(w.start)
            .bind(w.end)
            .bind(w.start)
            .bind(w.end)
            .fetch_all(&self.0)
            .await?
            .into_iter()
            .map(|r| {
                let money = |i: usize| {
                    Money::parse(r.try_get(i)?).map_err(|e| sqlx::Error::Decode(Box::new(e)))
                };
                Ok(Bucket {
                    key: r.try_get(0)?,
                    label: r.try_get(1)?,
                    currency: r.try_get(2)?,
                    base_currency: r.try_get(3)?,
                    count: r.try_get(4)?,
                    missing: r.try_get(5)?,
                    amount: money(6)?,
                    base_amount: money(7)?,
                })
            })
            .collect()
    }
}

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
            .fetch_one(&self.0)
            .await?;
        let locations=sqlx::query_as::<_,(i64,String,i64,String)>("SELECT id,name,CAST(COALESCE(is_active,1) AS SIGNED),COALESCE(currency,'') FROM pos_locations WHERE business_id=? ORDER BY name,id LIMIT ? OFFSET ?").bind(b).bind(p.limit).bind(p.offset()).fetch_all(&self.0).await?.into_iter().map(|(id,name,active,currency)|RegisterLocation{id,name,is_active:active!=0,currency}).collect();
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
            AND COALESCE(m.occurred_at,m.created_at)>=? AND COALESCE(m.occurred_at,m.created_at)<?
            AND (m.to_place='outside' OR (m.to_place='' AND m.type='cash_out'))
            AND m.type NOT IN ('drop','cash_in','swap_out','swap_in','customer_payment','customer_deposit','adjustment')
            AND m.review_status NOT IN ('voided','rejected') GROUP BY k,label,curr,bc");
        sqlx::query(&sql)
            .bind(b)
            .bind(w.location)
            .bind(w.location)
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

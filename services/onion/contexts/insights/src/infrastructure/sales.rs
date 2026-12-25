use super::{cents, Store};
use crate::domain::span::{slot_day, Span};
use chrono::NaiveDate;
use chrono_tz::Tz;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Pos,
    Store,
    Invoices,
    /// Invoices to a customer who came through a won deal or a contract.
    Deals,
}
impl Source {
    /// The app the sales come from, as the contract names it.
    pub fn app(self) -> &'static str {
        match self {
            Self::Pos => "pos",
            Self::Store => "erp",
            Self::Invoices => "finance",
            Self::Deals => "crm",
        }
    }
}
#[derive(Default)]
pub struct Revenue {
    pub amounts: BTreeMap<(NaiveDate, Source), i64>,
    /// The sources that could not be read, so `amounts` is short of their sales.
    pub missing: BTreeSet<Source>,
}
impl Revenue {
    pub fn total(&self) -> i64 {
        self.amounts.values().sum()
    }
}
/// The apps whose sales are missing from any of these figures.
pub fn missing_sources(figures: &[&Revenue]) -> Vec<String> {
    let missing: BTreeSet<Source> = figures.iter().flat_map(|r| &r.missing).copied().collect();
    missing.into_iter().map(|s| s.app().into()).collect()
}

pub struct Locale {
    pub currency: String,
    pub tz: Tz,
}
impl Store {
    pub async fn locale(&self, b: i64) -> sqlx::Result<Locale> {
        let (currency, zone) = sqlx::query_as::<_, (String, String)>("SELECT COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD'),COALESCE(NULLIF(TRIM(timezone),''),'UTC') FROM businesses WHERE id=?")
            .bind(b).fetch_optional(&self.0).await?
            .unwrap_or_else(|| ("USD".into(), "UTC".into()));
        Ok(Locale {
            currency,
            tz: zone.parse().unwrap_or(Tz::UTC),
        })
    }
    /// Today on the business's own calendar.
    pub async fn today(&self, b: i64) -> sqlx::Result<NaiveDate> {
        let locale = self.locale(b).await?;
        Ok(chrono::Utc::now().with_timezone(&locale.tz).date_naive())
    }
    /// The one definition of revenue, which every revenue figure adds up from:
    /// - till, menu and table orders on the day they were paid, less their refunds;
    /// - online store orders on the day they were placed, once confirmed;
    /// - other invoices on the day they were paid.
    ///
    /// Amounts in another currency than the business's are left out. A source that cannot be read
    /// within 10 seconds is named in `missing`, and only when none can is it an error.
    pub async fn revenue(&self, b: i64, s: Span, l: &Locale) -> sqlx::Result<Revenue> {
        // A tab counts when it is rung up, so its invoice is skipped below, and a tab whose
        // invoice was cancelled was never paid. A gift card counts when it is spent, not sold.
        // Older orders keep their location in branch_id or only on their session. A total can be
        // NULL, and a slot of only those would add up to NULL, so it counts as 0.
        let pos = async {
            sqlx::query_as::<_, (i64, f64)>("SELECT /*+ MAX_EXECUTION_TIME(10000) */ slot,CAST(SUM(net) AS DOUBLE) FROM (
                SELECT CAST(FLOOR(UNIX_TIMESTAMP(o.paid_at)/900) AS SIGNED) slot,GREATEST(COALESCE(o.total,0)
                -COALESCE((SELECT SUM(r.amount) FROM pos_refunds r WHERE r.order_id=o.id AND r.business_id=o.business_id),0)
                -COALESCE((SELECT SUM(g.amount) FROM pos_gift_card_transactions g WHERE g.business_id=o.business_id AND g.type='issue' AND g.order_ref=CONCAT('order:',o.id)),0),0) net
                FROM pos_orders o LEFT JOIN pos_sessions s ON s.id=o.session_id AND s.business_id=o.business_id
                LEFT JOIN pos_locations p ON p.business_id=o.business_id AND p.id=COALESCE(NULLIF(o.location_id,0),NULLIF(o.branch_id,0),NULLIF(s.location_id,0))
                WHERE o.business_id=? AND o.payment_status IN ('paid','refunded') AND o.paid_at>=? AND o.paid_at<?
                AND COALESCE(NULLIF(UPPER(TRIM(p.currency)),''),?)=?
                AND NOT (o.payment_method<=>'on_account' AND EXISTS(SELECT 1 FROM finance_invoices i WHERE i.business_id=o.business_id AND i.source_type='pos_order' AND i.source_id=o.id AND i.status IN ('cancelled','void')))
                ) orders GROUP BY slot")
                .bind(b).bind(s.from).bind(s.until).bind(&l.currency).bind(&l.currency).fetch_all(&self.0).await
        };
        let store = async {
            sqlx::query_as::<_, (i64, f64)>("SELECT /*+ MAX_EXECUTION_TIME(10000) */ CAST(FLOOR(UNIX_TIMESTAMP(created_at)/900) AS SIGNED) slot,CAST(SUM(total) AS DOUBLE)
                FROM store_orders WHERE business_id=? AND created_at>=? AND created_at<?
                AND status IN ('confirmed','processing','shipped','delivered','completed') GROUP BY slot")
                .bind(b).bind(s.from).bind(s.until).fetch_all(&self.0).await
        };
        let invoices = async {
            sqlx::query_as::<_, (NaiveDate, bool, f64)>("SELECT /*+ MAX_EXECUTION_TIME(10000) */ i.reporting_date,c.customer_id IS NOT NULL won,CAST(SUM(COALESCE(i.total,0)) AS DOUBLE)
                FROM finance_invoices i LEFT JOIN (SELECT customer_id FROM crm_deals WHERE business_id=? AND status='won'
                    UNION SELECT customer_id FROM crm_contracts WHERE business_id=? AND signed_at IS NOT NULL) c ON c.customer_id=i.customer_id
                WHERE i.business_id=? AND i.status='paid' AND i.reporting_date BETWEEN ? AND ? AND NOT (i.source_type<=>'pos_order')
                AND COALESCE(NULLIF(UPPER(TRIM(i.currency)),''),'USD')=? GROUP BY i.reporting_date,won")
                .bind(b).bind(b).bind(b).bind(s.first).bind(s.last).bind(&l.currency).fetch_all(&self.0).await
        };
        let (pos, store, invoices) = tokio::join!(pos, store, invoices);
        let sales = |rows: Vec<(i64, f64)>, source| -> Vec<(NaiveDate, Source, f64)> {
            let day = |(slot, amount)| slot_day(slot, l.tz).map(|day| (day, source, amount));
            rows.into_iter().filter_map(day).collect()
        };
        let billed = |rows: Vec<(NaiveDate, bool, f64)>| -> Vec<(NaiveDate, Source, f64)> {
            let source = |won| if won { Source::Deals } else { Source::Invoices };
            let row = |(day, won, amount)| (day, source(won), amount);
            rows.into_iter().map(row).collect()
        };
        let mut revenue = Revenue::default();
        let mut unread = None;
        for (source, rows) in [
            (Source::Pos, pos.map(|rows| sales(rows, Source::Pos))),
            (Source::Store, store.map(|rows| sales(rows, Source::Store))),
            (Source::Invoices, invoices.map(billed)),
        ] {
            match rows {
                Ok(rows) => {
                    for (day, source, amount) in rows {
                        *revenue.amounts.entry((day, source)).or_default() += cents(amount);
                    }
                }
                Err(error) => {
                    eprintln!(
                        "insights: Failed to load {} revenue of business {b}: {error}",
                        source.app()
                    );
                    revenue.missing.insert(source);
                    unread = Some(error);
                }
            }
        }
        match unread {
            Some(error) if revenue.missing.len() == 3 => Err(error),
            _ => Ok(revenue),
        }
    }
    /// Approved expenses by day, in the business's currency.
    pub async fn spending(
        &self,
        b: i64,
        s: Span,
        l: &Locale,
    ) -> sqlx::Result<BTreeMap<NaiveDate, i64>> {
        Ok(sqlx::query_as::<_, (NaiveDate, f64)>(
            "SELECT expense_date,CAST(SUM(amount) AS DOUBLE) FROM finance_expenses
            WHERE business_id=? AND status='approved' AND expense_date BETWEEN ? AND ?
            AND COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD')=? GROUP BY expense_date",
        )
        .bind(b)
        .bind(s.first)
        .bind(s.last)
        .bind(&l.currency)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .map(|(day, amount)| (day, cents(amount)))
        .collect())
    }
}

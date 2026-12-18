use crate::{domain::CategoryError, infrastructure::Store, wire::ExpenseCategory};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
pub struct Expenses {
    pub names: Arc<dyn onion_activity::infrastructure::ActorNameReader>,
    pub files: onion_cdn::file_links::FileLinks,
    pub store: Store,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}
impl Expenses {
    pub async fn read(
        &self,
        b: i64,
        id: i64,
        details: bool,
    ) -> Result<crate::wire::GetExpenseResponse, crate::domain::review::Failure> {
        use crate::{
            domain::{review::needs_rate, REGISTER},
            wire::*,
        };
        use sqlx::Row;
        let row = self.store.detail(b, id).await?;
        let mut e = crate::infrastructure::records::expense(&row)?;
        let mut register = None;
        if e.source_type.as_deref() == Some(REGISTER) {
            if e.review_version.unwrap_or_default() > 0 {
                // The Finance transaction has committed. A later read retries missed delivery.
                if self.store.sync(b, &e).await.is_ok() {
                    self.backplane
                        .invalidate(&[format!("cache:pos_cash_movements:{b}:*")])
                        .await
                }
            }
            if details {
                let base = self.store.base(b).await?;
                let mut d = RegisterExpenseDetails {
                    needs_rate: needs_rate(&e, &base),
                    base_currency: base,
                    review_reason: row.try_get("review_reason")?,
                    reviewed_at: row.try_get("reviewed_at")?,
                    ..Default::default()
                };
                if let Some(actor) = row.try_get::<Option<i64>, _>("reviewed_by")? {
                    d.reviewed_by_name = self
                        .names
                        .business_user_name(b, actor)
                        .await
                        .ok()
                        .filter(|v| !v.is_empty());
                }
                if let Some(entry) = e.source_id {
                    if let Ok(Some((cashier, location, name))) = self.store.entry(b, entry).await {
                        d.location_name = location;
                        d.cashier_name = match (name, cashier) {
                            (None, Some(user)) => self
                                .names
                                .business_user_name(b, user)
                                .await
                                .ok()
                                .filter(|v| !v.is_empty()),
                            (name, _) => name,
                        };
                    }
                }
                register = Some(Box::new(d));
            }
        }
        if let Some(url) = self.files.delivery(&self.store.0, b, &e.receipt_url).await {
            e.receipt_url = url
        }
        Ok(GetExpenseResponse {
            expense: Some(Box::new(e)),
            register,
        })
    }
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:expenses:{b}:*"),
                format!("cache:invoices:{b}:*"),
            ])
            .await;
    }
    pub async fn create_category(
        &self,
        b: i64,
        actor: i64,
        name: &str,
        color: &str,
    ) -> Result<(ExpenseCategory, bool), CategoryError> {
        if let Some(existing) = self.store.find(b, name).await? {
            return Ok((existing, false));
        }
        let id = match self.store.insert(b, actor, name, color).await {
            Err(CategoryError::Taken) => {
                return Ok((
                    self.store
                        .find(b, name)
                        .await?
                        .ok_or(CategoryError::Storage)?,
                    false,
                ))
            }
            result => result?,
        };
        self.invalidate(b).await;
        Ok((self.store.category(b, id).await?, true))
    }
}

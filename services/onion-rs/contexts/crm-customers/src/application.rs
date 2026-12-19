use crate::{customer::*, dashboard::GetDashboardResponse};
use onion_platform::{backplane::Backplane, tenant::TenantResolver};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait Repository: Send + Sync {
    async fn members(
        &self,
        b: i64,
        limit: i32,
        offset: i32,
    ) -> sqlx::Result<Vec<crate::domain::Member>>;
    async fn rewards(&self, b: i64, active: bool) -> sqlx::Result<Vec<crate::domain::Reward>>;
    async fn save_reward(
        &self,
        b: i64,
        actor: i64,
        f: crate::domain::Reward,
    ) -> sqlx::Result<Option<i64>>;
    async fn tiers(
        &self,
        b: i64,
        page: Option<(i64, i64)>,
    ) -> sqlx::Result<(Vec<crate::loyalty::LoyaltyTier>, i64)>;
    async fn save_tier(
        &self,
        b: i64,
        actor: i64,
        id: Option<i64>,
        f: crate::loyalty::CreateLoyaltyTierRequest,
    ) -> Result<i64, crate::domain::TierError>;
    async fn remove_tier(&self, b: i64, id: i64) -> Result<(), crate::domain::TierError>;
    async fn set_config(
        &self,
        b: i64,
        actor: i64,
        f: crate::loyalty::UpdateLoyaltyConfigRequest,
    ) -> sqlx::Result<()>;
    async fn config(&self, b: i64) -> sqlx::Result<crate::loyalty::LoyaltyConfig>;
    async fn points(
        &self,
        b: i64,
        actor: i64,
        input: &crate::domain::Points,
        redeem: bool,
        cfg: &crate::loyalty::LoyaltyConfig,
    ) -> Result<(), crate::domain::PointsError>;
    async fn visit(&self, b: i64, actor: i64, id: i64, amount: f64) -> sqlx::Result<()>;
    async fn email_exists(&self, b: i64, email: &str) -> sqlx::Result<bool>;
    async fn merge(&self, b: i64, actor: i64, primary: i64, secondary: i64) -> sqlx::Result<()>;
    async fn transactions(
        &self,
        b: i64,
        id: i64,
        page: i64,
        page_size: i64,
    ) -> sqlx::Result<crate::loyalty::ListLoyaltyTransactionsResponse>;
    async fn timeline(
        &self,
        b: i64,
        id: i64,
        cursor: Option<crate::domain::Cursor>,
        limit: i32,
    ) -> sqlx::Result<crate::domain::Timeline>;
    async fn create(
        &self,
        b: i64,
        actor: i64,
        input: CreateCustomerRequest,
        tags_present: bool,
        consent_present: bool,
    ) -> sqlx::Result<i64>;
    async fn update(&self, b: i64, c: Customer) -> sqlx::Result<bool>;
    async fn delete(&self, b: i64, id: i64) -> sqlx::Result<bool>;
    async fn list(&self, b: i64, f: ListCustomersRequest) -> sqlx::Result<ListCustomersResponse>;
    async fn get(&self, b: i64, id: i64) -> sqlx::Result<Option<Customer>>;
    async fn dashboard(&self, b: i64) -> sqlx::Result<GetDashboardResponse>;
}
impl Customers {
    pub async fn points(
        &self,
        b: i64,
        actor: i64,
        input: &crate::domain::Points,
        redeem: bool,
    ) -> Result<(), crate::domain::PointsError> {
        let cfg = self.repo.config(b).await.unwrap_or_else(|_| {
            eprintln!("crm: loyalty configuration unavailable, using default tier thresholds");
            crate::domain::defaults()
        });
        self.repo.points(b, actor, input, redeem, &cfg).await?;
        self.invalidate(b).await;
        Ok(())
    }
    pub async fn visit(
        &self,
        b: i64,
        actor: i64,
        id: i64,
        amount: f64,
        award: bool,
    ) -> sqlx::Result<()> {
        self.repo.visit(b, actor, id, amount).await?;
        self.backplane
            .invalidate(&[format!("crm:dashboard:{b}|domain=v2")])
            .await;
        if award && amount > 0. {
            let cfg = match self.repo.config(b).await {
                Ok(cfg) if cfg.is_enabled && cfg.points_per_currency_unit > 0. => cfg,
                Ok(_) => return Ok(()),
                Err(_) => {
                    eprintln!("crm: failed to load visit award configuration");
                    return Ok(());
                }
            };
            let points =
                ((amount * 100.).round() * cfg.points_per_currency_unit / 100.).round() as i64;
            if points > 0 {
                let input = crate::domain::Points {
                    customer_id: id,
                    points,
                    description: format!("Points earned for visit (spend: {amount:.2})"),
                    ..Default::default()
                };
                if self.points(b, actor, &input, false).await.is_err() {
                    eprintln!("crm: failed to award visit points")
                }
            }
        }
        Ok(())
    }
    pub async fn import(
        &self,
        b: i64,
        actor: i64,
        items: Vec<(CreateCustomerRequest, bool)>,
        dedupe: bool,
    ) -> (usize, usize) {
        if items.is_empty() {
            return (0, 0);
        }
        let (mut imported, mut failed) = (0, 0);
        for (item, tags) in items {
            if dedupe && !item.email.is_empty() {
                match self.repo.email_exists(b, &item.email).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => {
                        failed += 1;
                        continue;
                    }
                }
            }
            match self.repo.create(b, actor, item, tags, false).await {
                Ok(_) => imported += 1,
                Err(_) => failed += 1,
            }
        }
        self.invalidate(b).await;
        (imported, failed)
    }
    pub async fn history(
        &self,
        b: i64,
        id: i64,
        export: bool,
    ) -> sqlx::Result<(
        Vec<crate::loyalty::LoyaltyTransaction>,
        Vec<crate::domain::Entry>,
    )> {
        let mut transactions = Vec::new();
        for page in 1.. {
            match self
                .repo
                .transactions(b, id, page, if export { 100 } else { 10 })
                .await
            {
                Ok(batch) => {
                    if batch.transactions.is_empty() {
                        break;
                    }
                    transactions.extend(batch.transactions);
                    if !export || transactions.len() as i64 >= batch.total {
                        break;
                    }
                }
                Err(e) if export => return Err(e),
                Err(_) => {
                    eprintln!("crm: failed to load loyalty history for customer detail");
                    break;
                }
            }
        }
        let visits = match self.repo.timeline(b, id, None, 100).await {
            Ok(page) => page.entries,
            Err(e) if export => return Err(e),
            Err(_) => {
                eprintln!("crm: failed to load visits for customer detail");
                Vec::new()
            }
        };
        Ok((transactions, visits))
    }
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[
                format!("cache:customer:{b}:*"),
                format!("crm:dashboard:{b}|domain=v2"),
            ])
            .await;
    }
}
pub struct Customers {
    pub repo: Arc<dyn Repository>,
    pub tenant: Arc<dyn TenantResolver>,
    pub backplane: Arc<Backplane>,
}

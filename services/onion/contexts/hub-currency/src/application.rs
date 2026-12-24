use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use onion_organization_currency::Refresher;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    lookup_currency, normalize_code, parse_rate, AcceptedCurrency, CurrencyError, ExchangeRate,
    RateChange,
};

const DEFAULT_CHANGES_PAGE: i32 = 20;
const MAX_CHANGES_PAGE: i32 = 100;
/// How long adding a currency may wait for its first rate.
const FIRST_RATE_TIMEOUT: Duration = Duration::from_secs(5);

#[async_trait]
pub trait Store: Send + Sync {
    async fn rate_gap_percent(&self, business_id: i64) -> Result<Option<String>, CurrencyError>;
    async fn save_rate_gap_percent(
        &self,
        business_id: i64,
        user_id: i64,
        percent: &str,
    ) -> Result<(), CurrencyError>;
    async fn base_currency(&self, business_id: i64) -> Result<String, CurrencyError>;
    async fn list(&self, business_id: i64) -> Result<Vec<AcceptedCurrency>, CurrencyError>;
    async fn accept(
        &self,
        business_id: i64,
        user_id: i64,
        currency: AcceptedCurrency,
    ) -> Result<AcceptedCurrency, CurrencyError>;
    async fn remove(&self, business_id: i64, user_id: i64, code: &str)
        -> Result<(), CurrencyError>;
    async fn rates(&self, business_id: i64)
        -> Result<HashMap<String, ExchangeRate>, CurrencyError>;
    async fn set_manual_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<ExchangeRate, CurrencyError>;
    async fn clear_manual_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<ExchangeRate, CurrencyError>;
    async fn rate_changes(
        &self,
        business_id: i64,
        code: &str,
        before_id: i64,
        limit: i64,
    ) -> Result<Vec<RateChange>, CurrencyError>;
}

pub struct CurrencyService {
    store: Arc<dyn Store>,
    tenant: Arc<dyn TenantResolver>,
    refresher: Refresher,
}

impl CurrencyService {
    pub fn new(
        store: Arc<dyn Store>,
        tenant: Arc<dyn TenantResolver>,
        refresher: Refresher,
    ) -> Self {
        Self {
            store,
            tenant,
            refresher,
        }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    async fn base_currency(&self, business_id: i64) -> Result<AcceptedCurrency, CurrencyError> {
        let raw = self.store.base_currency(business_id).await?;
        let code = normalize_code(&raw);
        let minor_units = lookup_currency(&code)
            .map(|currency| currency.minor_units)
            .unwrap_or(2);
        Ok(AcceptedCurrency {
            code,
            minor_units,
            is_base: true,
        })
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<AcceptedCurrency>, CurrencyError> {
        let base = self.base_currency(business_id).await?;
        let others = self.store.list(business_id).await?;
        let mut out = Vec::with_capacity(others.len() + 1);
        let base_code = base.code.clone();
        out.push(base);
        for currency in others {
            if currency.code == base_code {
                continue;
            }
            out.push(currency);
        }
        Ok(out)
    }

    pub async fn add(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<AcceptedCurrency, CurrencyError> {
        let known = lookup_currency(code).ok_or(CurrencyError::UnknownCurrency)?;
        let base = self.base_currency(business_id).await?;
        if known.code == base.code {
            return Ok(base);
        }
        let accepted = self
            .store
            .accept(
                business_id,
                user_id,
                AcceptedCurrency {
                    code: known.code,
                    minor_units: known.minor_units,
                    is_base: false,
                },
            )
            .await?;
        self.fill_first_rate(business_id, &base.code, &accepted.code)
            .await;
        Ok(accepted)
    }

    /// The currency is already accepted, so a failure here only leaves its rate
    /// to the daily refresh.
    async fn fill_first_rate(&self, business_id: i64, base: &str, code: &str) {
        let fill = async {
            // Adding a currency that is already accepted must not fetch again.
            let stored = self.store.rates(business_id).await;
            let stored = stored.map_err(|error| error.to_string())?;
            if stored
                .get(code)
                .is_some_and(|rate| !rate.auto_rate.is_empty())
            {
                return Ok(());
            }
            self.refresher
                .fill(business_id, base, code)
                .await
                .map_err(|error| error.to_string())
        };
        let error = match tokio::time::timeout(FIRST_RATE_TIMEOUT, fill).await {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(_) => "timed out".to_string(),
        };
        eprintln!(
            "Exchange rate not filled for a new currency business_id={business_id} code={code} base={base} error={error}"
        );
    }

    pub async fn remove(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<(), CurrencyError> {
        let normalized = normalize_code(code);
        let base = self.base_currency(business_id).await?;
        if normalized == base.code {
            return Err(CurrencyError::BaseCurrency);
        }
        self.store.remove(business_id, user_id, &normalized).await
    }

    pub async fn rate_gap_percent(&self, business_id: i64) -> Result<String, CurrencyError> {
        let stored = self.store.rate_gap_percent(business_id).await?;
        Ok(crate::domain::canonical(stored.as_deref().unwrap_or("5")))
    }

    pub async fn set_rate_gap_percent(
        &self,
        business_id: i64,
        user_id: i64,
        percent: &str,
    ) -> Result<String, CurrencyError> {
        let value = crate::domain::canonical(percent);
        self.store
            .save_rate_gap_percent(business_id, user_id, &value)
            .await?;
        Ok(value)
    }

    pub async fn rates(
        &self,
        business_id: i64,
    ) -> Result<(String, Vec<ExchangeRate>), CurrencyError> {
        let accepted = self.list(business_id).await?;
        let stored = self.store.rates(business_id).await?;
        let base = accepted
            .first()
            .map(|currency| currency.code.clone())
            .unwrap_or_default();
        let mut out = Vec::with_capacity(accepted.len().saturating_sub(1));
        for currency in accepted.into_iter().skip(1) {
            let mut rate = stored.get(&currency.code).cloned().unwrap_or_default();
            rate.code = currency.code;
            rate.minor_units = currency.minor_units;
            out.push(rate);
        }
        Ok((base, out))
    }

    pub async fn set_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<ExchangeRate, CurrencyError> {
        let accepted = self.accepted_other(business_id, code).await?;
        let canonical = parse_rate(rate)?;
        let mut out = self
            .store
            .set_manual_rate(business_id, user_id, &accepted.code, &canonical)
            .await?;
        out.minor_units = accepted.minor_units;
        Ok(out)
    }

    pub async fn clear_rate(
        &self,
        business_id: i64,
        user_id: i64,
        code: &str,
    ) -> Result<ExchangeRate, CurrencyError> {
        let accepted = self.accepted_other(business_id, code).await?;
        let mut out = self
            .store
            .clear_manual_rate(business_id, user_id, &accepted.code)
            .await?;
        out.minor_units = accepted.minor_units;
        Ok(out)
    }

    pub async fn rate_changes(
        &self,
        business_id: i64,
        code: &str,
        before_id: i64,
        page_size: i32,
    ) -> Result<(Vec<RateChange>, i64), CurrencyError> {
        let page_size = if page_size <= 0 {
            DEFAULT_CHANGES_PAGE
        } else if page_size > MAX_CHANGES_PAGE {
            MAX_CHANGES_PAGE
        } else {
            page_size
        };
        let mut changes = self
            .store
            .rate_changes(
                business_id,
                &normalize_code(code),
                before_id,
                i64::from(page_size) + 1,
            )
            .await?;
        if changes.len() <= page_size as usize {
            return Ok((changes, 0));
        }
        changes.truncate(page_size as usize);
        let next = changes.last().map(|change| change.id).unwrap_or(0);
        Ok((changes, next))
    }

    async fn accepted_other(
        &self,
        business_id: i64,
        code: &str,
    ) -> Result<AcceptedCurrency, CurrencyError> {
        let normalized = normalize_code(code);
        let accepted = self.list(business_id).await?;
        for currency in accepted {
            if currency.code != normalized {
                continue;
            }
            if currency.is_base {
                return Err(CurrencyError::BaseRate);
            }
            return Ok(currency);
        }
        Err(CurrencyError::NotAccepted)
    }
}

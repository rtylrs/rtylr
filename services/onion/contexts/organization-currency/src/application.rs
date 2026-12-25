use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{round_rate, AcceptedCurrency, CurrencyError};

const REFRESH_PAGE: usize = 200;

#[async_trait]
pub trait RateSource: Send + Sync {
    async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError>;
}

#[async_trait]
pub trait RefreshStore: Send + Sync {
    async fn businesses_accepting_currencies(
        &self,
        after_id: i64,
        limit: i64,
    ) -> Result<Vec<i64>, CurrencyError>;
    async fn accepted_currencies(
        &self,
        business_id: i64,
    ) -> Result<Vec<AcceptedCurrency>, CurrencyError>;
    async fn set_auto_rate(
        &self,
        business_id: i64,
        code: &str,
        rate: &str,
    ) -> Result<bool, CurrencyError>;
}

type Rates = Arc<HashMap<String, String>>;

/// Counts currencies, except for `businesses`. A currency the source does not
/// publish, or that was removed meanwhile, is skipped rather than failed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshResult {
    pub businesses: usize,
    pub written: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub failures: usize,
}

pub struct Refresher {
    store: Arc<dyn RefreshStore>,
    source: Arc<dyn RateSource>,
}

impl Refresher {
    pub fn new(store: Arc<dyn RefreshStore>, source: Arc<dyn RateSource>) -> Self {
        Self { store, source }
    }

    pub async fn run(&self) -> Result<(), CurrencyError> {
        let result = self.refresh().await;
        eprintln!(
            "Exchange rate refresh finished businesses={} written={} unchanged={} skipped={} failures={}",
            result.businesses, result.written, result.unchanged, result.skipped, result.failures
        );
        if result.failures > 0 {
            return Err(CurrencyError::Other(format!(
                "exchange rate refresh: {} failures",
                result.failures
            )));
        }
        Ok(())
    }

    pub async fn refresh(&self) -> RefreshResult {
        let mut result = RefreshResult::default();
        // Each base is fetched once per run, and one that failed is not retried.
        let mut published = HashMap::new();
        let mut after = 0i64;
        loop {
            let ids = match self
                .store
                .businesses_accepting_currencies(after, REFRESH_PAGE as i64)
                .await
            {
                Ok(ids) => ids,
                Err(error) => {
                    eprintln!(
                        "Exchange rate refresh could not list businesses after_id={after} error={error}"
                    );
                    result.failures += 1;
                    return result;
                }
            };
            for business_id in &ids {
                result.businesses += 1;
                self.refresh_business(*business_id, &mut published, &mut result)
                    .await;
            }
            match ids.last() {
                Some(last) if ids.len() == REFRESH_PAGE => after = *last,
                _ => return result,
            }
        }
    }

    /// Stores the current rate of one currency, for a business that just accepted it.
    pub async fn fill(
        &self,
        business_id: i64,
        base: &str,
        code: &str,
    ) -> Result<(), CurrencyError> {
        let rates = self.source.latest(base).await?;
        self.store_rate(business_id, code, &rates).await?;
        Ok(())
    }

    async fn refresh_business(
        &self,
        business_id: i64,
        published: &mut HashMap<String, Result<Rates, CurrencyError>>,
        result: &mut RefreshResult,
    ) {
        let accepted = match self.store.accepted_currencies(business_id).await {
            Ok(accepted) => accepted,
            Err(error) => {
                eprintln!(
                    "Exchange rate refresh could not read a business's currencies business_id={business_id} error={error}"
                );
                result.failures += 1;
                return;
            }
        };
        let Some((base, others)) = accepted.split_first() else {
            eprintln!(
                "Exchange rate refresh could not read a business's currencies business_id={business_id} error=no base currency"
            );
            result.failures += 1;
            return;
        };
        let base = base.code.as_str();
        for currency in others {
            let code = currency.code.as_str();
            let stored = match self.rates_for(base, published).await {
                Ok(rates) => self.store_rate(business_id, code, &rates).await,
                Err(error) => Err(error),
            };
            let error = match stored {
                Ok(changed) => {
                    if changed {
                        result.written += 1;
                    } else {
                        result.unchanged += 1;
                    }
                    continue;
                }
                Err(error) => error,
            };
            let outcome = if matches!(error, CurrencyError::Other(_)) {
                result.failures += 1;
                "failed for"
            } else {
                result.skipped += 1;
                "skipped"
            };
            eprintln!(
                "Exchange rate refresh {outcome} a currency business_id={business_id} code={code} base={base} error={error}"
            );
        }
    }

    async fn store_rate(
        &self,
        business_id: i64,
        code: &str,
        rates: &HashMap<String, String>,
    ) -> Result<bool, CurrencyError> {
        let raw = rates.get(code).ok_or(CurrencyError::NotPublished)?;
        self.store
            .set_auto_rate(business_id, code, &round_rate(raw)?)
            .await
    }

    async fn rates_for(
        &self,
        base: &str,
        published: &mut HashMap<String, Result<Rates, CurrencyError>>,
    ) -> Result<Rates, CurrencyError> {
        if let Some(rates) = published.get(base) {
            return rates.clone();
        }
        let rates = self.source.latest(base).await.map(Arc::new);
        published.insert(base.to_string(), rates.clone());
        rates
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;

    use super::*;
    use crate::domain::AcceptedCurrency;

    #[derive(Default)]
    struct FakeSource {
        rates: HashMap<String, HashMap<String, String>>,
        fail: HashSet<String>,
        refuse: HashSet<String>,
        calls: Mutex<HashMap<String, usize>>,
    }

    #[async_trait]
    impl RateSource for FakeSource {
        async fn latest(&self, base: &str) -> Result<HashMap<String, String>, CurrencyError> {
            *self
                .calls
                .lock()
                .unwrap()
                .entry(base.to_string())
                .or_default() += 1;
            if self.fail.contains(base) {
                return Err(CurrencyError::Other("source down".to_string()));
            }
            if self.refuse.contains(base) {
                return Err(CurrencyError::BaseRefused(base.to_string()));
            }
            Ok(self
                .rates
                .get(base)
                .cloned()
                .map(|rates| {
                    rates
                        .into_iter()
                        .map(|(code, rate)| (code, rate.to_string()))
                        .collect()
                })
                .unwrap_or_default())
        }
    }

    struct FakeRefreshStore {
        ids: Vec<i64>,
        rows: HashMap<i64, Vec<AcceptedCurrency>>,
        pages: Mutex<usize>,
        stored: Mutex<HashMap<String, String>>,
        refuse: HashSet<String>,
        current: HashMap<String, String>,
    }

    #[async_trait]
    impl RefreshStore for FakeRefreshStore {
        async fn businesses_accepting_currencies(
            &self,
            after_id: i64,
            limit: i64,
        ) -> Result<Vec<i64>, CurrencyError> {
            *self.pages.lock().unwrap() += 1;
            Ok(self
                .ids
                .iter()
                .copied()
                .filter(|id| *id > after_id)
                .take(limit as usize)
                .collect())
        }

        async fn accepted_currencies(
            &self,
            business_id: i64,
        ) -> Result<Vec<AcceptedCurrency>, CurrencyError> {
            Ok(self.rows.get(&business_id).cloned().unwrap_or_default())
        }

        async fn set_auto_rate(
            &self,
            business_id: i64,
            code: &str,
            rate: &str,
        ) -> Result<bool, CurrencyError> {
            let key = format!("{business_id}/{code}");
            if self.refuse.contains(&key) {
                return Err(CurrencyError::NotAccepted);
            }
            self.stored
                .lock()
                .unwrap()
                .insert(key.clone(), rate.to_string());
            Ok(self.current.get(&key).map(String::as_str) != Some(rate))
        }
    }

    fn accepted(codes: &[&str]) -> Vec<AcceptedCurrency> {
        codes
            .iter()
            .map(|code| AcceptedCurrency {
                code: (*code).to_string(),
            })
            .collect()
    }

    fn source(
        rates: Vec<(&str, Vec<(&str, &str)>)>,
        fail: &[&str],
        refuse: &[&str],
    ) -> Arc<FakeSource> {
        let mut map = HashMap::new();
        for (base, entries) in rates {
            let mut values = HashMap::new();
            for (code, rate) in entries {
                values.insert(code.to_string(), rate.to_string());
            }
            map.insert(base.to_string(), values);
        }
        Arc::new(FakeSource {
            rates: map,
            fail: fail.iter().map(|base| (*base).to_string()).collect(),
            refuse: refuse.iter().map(|base| (*base).to_string()).collect(),
            calls: Mutex::new(HashMap::new()),
        })
    }

    fn store(
        rows: Vec<(i64, Vec<&str>)>,
        current: &[(&str, &str)],
        refuse: &[&str],
    ) -> Arc<FakeRefreshStore> {
        let mut ids = Vec::new();
        let mut map = HashMap::new();
        for (id, codes) in rows {
            ids.push(id);
            map.insert(id, accepted(&codes));
        }
        ids.sort_unstable();
        Arc::new(FakeRefreshStore {
            ids,
            rows: map,
            pages: Mutex::new(0),
            stored: Mutex::new(HashMap::new()),
            refuse: refuse.iter().map(|key| (*key).to_string()).collect(),
            current: current
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        })
    }

    fn calls(source: &Arc<FakeSource>, base: &str) -> usize {
        source.calls.lock().unwrap().get(base).copied().unwrap_or(0)
    }

    #[tokio::test]
    async fn refresh_stores_each_business_rates_fetching_each_base_once() {
        let source = source(
            vec![
                (
                    "USD",
                    vec![
                        ("USD", "1"),
                        ("LBP", "89500"),
                        ("KWD", "0.307531"),
                        ("EUR", "9.2e-1"),
                    ],
                ),
                ("EUR", vec![("EUR", "1"), ("USD", "1.087")]),
            ],
            &[],
            &[],
        );
        let store = store(
            vec![
                (1, vec!["USD", "LBP", "KWD"]),
                (2, vec!["USD", "LBP", "EUR"]),
                (3, vec!["EUR", "USD", "THB"]),
            ],
            &[("2/LBP", "89500")],
            &[],
        );
        let refresher = Refresher::new(store.clone(), source.clone());
        let result = refresher.refresh().await;
        let expected = HashMap::from([
            ("1/LBP".to_string(), "89500".to_string()),
            ("1/KWD".to_string(), "0.307531".to_string()),
            ("2/LBP".to_string(), "89500".to_string()),
            ("2/EUR".to_string(), "0.92".to_string()),
            ("3/USD".to_string(), "1.087".to_string()),
        ]);
        let stored = store.stored.lock().unwrap().clone();
        assert_eq!(stored, expected);
        assert_eq!(calls(&source, "USD"), 1);
        assert_eq!(calls(&source, "EUR"), 1);
        assert_eq!(
            result,
            RefreshResult {
                businesses: 3,
                written: 4,
                unchanged: 1,
                skipped: 1,
                failures: 0,
            }
        );
    }

    #[tokio::test]
    async fn refresh_walks_every_page_of_businesses() {
        let total = 2 * REFRESH_PAGE + 50;
        let rows = (1..=total as i64)
            .map(|id| (id, vec!["USD", "LBP"]))
            .collect();
        let source = source(vec![("USD", vec![("LBP", "89500")])], &[], &[]);
        let store = store(rows, &[], &[]);
        let refresher = Refresher::new(store.clone(), source);
        let result = refresher.refresh().await;
        assert_eq!(result.businesses, total);
        assert_eq!(store.stored.lock().unwrap().len(), total);
        assert_eq!(*store.pages.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn a_failing_base_is_tried_once_and_the_rest_still_refresh() {
        let source = source(vec![("USD", vec![("LBP", "89500")])], &["EUR"], &[]);
        let store = store(
            vec![
                (1, vec!["EUR", "USD"]),
                (2, vec!["EUR", "USD"]),
                (3, vec!["USD", "LBP"]),
                (4, vec!["USD", "LBP"]),
            ],
            &[],
            &["4/LBP"],
        );
        let refresher = Refresher::new(store.clone(), source.clone());
        assert!(refresher.run().await.is_err());
        assert_eq!(calls(&source, "EUR"), 1);
        assert_eq!(
            store
                .stored
                .lock()
                .unwrap()
                .get("3/LBP")
                .map(String::as_str),
            Some("89500")
        );
        let result = refresher.refresh().await;
        assert_eq!(
            result,
            RefreshResult {
                businesses: 4,
                written: 1,
                unchanged: 0,
                skipped: 1,
                failures: 2,
            }
        );
    }

    #[tokio::test]
    async fn a_base_the_source_refuses_is_skipped_without_failing_the_run() {
        let source = source(vec![("USD", vec![("LBP", "89500")])], &[], &["XYZ"]);
        let store = store(
            vec![
                (1, vec!["XYZ", "USD"]),
                (2, vec!["XYZ", "USD"]),
                (3, vec!["USD", "LBP"]),
            ],
            &[],
            &[],
        );
        let refresher = Refresher::new(store.clone(), source.clone());
        refresher.run().await.unwrap();
        let result = refresher.refresh().await;
        assert_eq!(result.skipped, 2);
        assert_eq!(result.failures, 0);
        assert_eq!(calls(&source, "XYZ"), 2);
        assert_eq!(
            store
                .stored
                .lock()
                .unwrap()
                .get("3/LBP")
                .map(String::as_str),
            Some("89500")
        );
    }

    #[tokio::test]
    async fn missing_or_unusable_rates_are_counted_not_failed() {
        let source = source(
            vec![("USD", vec![("LBP", "1e-999999999"), ("KWD", "0.3075")])],
            &[],
            &[],
        );
        let rows = (1..=5)
            .map(|id| (id, vec!["USD", "LBP", "THB", "KWD"]))
            .collect();
        let store = store(rows, &[], &[]);
        let refresher = Refresher::new(store, source);
        let result = refresher.refresh().await;
        assert_eq!(result.skipped, 10);
        assert_eq!(result.written, 5);
        assert_eq!(result.failures, 0);
    }
}

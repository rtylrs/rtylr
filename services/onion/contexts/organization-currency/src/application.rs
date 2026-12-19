use std::collections::{HashMap, HashSet};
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefreshResult {
    pub businesses: usize,
    pub stored: usize,
    pub updated: usize,
    pub skipped: usize,
    pub refused_bases: usize,
    pub skipped_businesses: usize,
    pub failures: usize,
}

pub struct Refresher {
    store: Arc<dyn RefreshStore>,
    source: Arc<dyn RateSource>,
}

struct RunState {
    published: HashMap<String, Arc<HashMap<String, String>>>,
    refused: HashSet<String>,
    failed: HashSet<String>,
    missing: HashSet<String>,
    result: RefreshResult,
}

impl RunState {
    fn new() -> Self {
        Self {
            published: HashMap::new(),
            refused: HashSet::new(),
            failed: HashSet::new(),
            missing: HashSet::new(),
            result: RefreshResult::default(),
        }
    }
}

impl Refresher {
    pub fn new(store: Arc<dyn RefreshStore>, source: Arc<dyn RateSource>) -> Self {
        Self { store, source }
    }

    pub async fn run(&self) -> Result<(), CurrencyError> {
        let result = self.refresh().await?;
        if result.failures > 0 {
            eprintln!(
                "Exchange rate refresh finished with failures businesses={} stored={} updated={} skipped={} refused_bases={} skipped_businesses={} failures={}",
                result.businesses,
                result.stored,
                result.updated,
                result.skipped,
                result.refused_bases,
                result.skipped_businesses,
                result.failures
            );
            return Err(CurrencyError::Other(format!(
                "exchange rate refresh: {} failures",
                result.failures
            )));
        }
        eprintln!(
            "Exchange rate refresh finished businesses={} stored={} updated={} skipped={} refused_bases={} skipped_businesses={} failures={}",
            result.businesses,
            result.stored,
            result.updated,
            result.skipped,
            result.refused_bases,
            result.skipped_businesses,
            result.failures
        );
        Ok(())
    }

    pub async fn refresh(&self) -> Result<RefreshResult, CurrencyError> {
        let mut state = RunState::new();
        let mut after = 0i64;
        loop {
            let ids = self
                .store
                .businesses_accepting_currencies(after, REFRESH_PAGE as i64)
                .await
                .map_err(|error| CurrencyError::Other(format!("list businesses: {error}")))?;
            for business_id in &ids {
                state.result.businesses += 1;
                self.refresh_business(*business_id, &mut state).await;
            }
            if ids.len() < REFRESH_PAGE {
                return Ok(state.result);
            }
            let Some(last) = ids.last() else {
                return Ok(state.result);
            };
            after = *last;
        }
    }

    async fn refresh_business(&self, business_id: i64, state: &mut RunState) {
        let accepted = match self.store.accepted_currencies(business_id).await {
            Ok(accepted) => accepted,
            Err(error) => {
                eprintln!(
                    "Exchange rate refresh could not read a business's currencies business_id={business_id} error={error}"
                );
                state.result.failures += 1;
                return;
            }
        };
        let Some(first) = accepted.first() else {
            eprintln!(
                "Exchange rate refresh could not read a business's currencies business_id={business_id} error=no base currency"
            );
            state.result.failures += 1;
            return;
        };
        let base = first.code.clone();
        let Some(rates) = self.rates_for(&base, state).await else {
            return;
        };
        for currency in accepted.iter().skip(1) {
            let raw = rates.get(&currency.code);
            let rate = match raw {
                Some(raw) => round_rate(raw),
                None => Err(CurrencyError::InvalidRate),
            };
            let Ok(rate) = rate else {
                state.result.skipped += 1;
                let key = format!("{base}/{}", currency.code);
                if state.missing.insert(key) {
                    eprintln!(
                        "Exchange rate source has no usable rate base={base} code={} rate={}",
                        currency.code,
                        raw.map(String::as_str).unwrap_or("")
                    );
                }
                continue;
            };
            match self
                .store
                .set_auto_rate(business_id, &currency.code, &rate)
                .await
            {
                Ok(changed) => {
                    state.result.stored += 1;
                    if changed {
                        state.result.updated += 1;
                    }
                }
                Err(CurrencyError::NotAccepted) => {}
                Err(error) => {
                    eprintln!(
                        "Exchange rate refresh could not store a rate business_id={business_id} code={} error={error}",
                        currency.code
                    );
                    state.result.failures += 1;
                }
            }
        }
    }

    async fn rates_for(
        &self,
        base: &str,
        state: &mut RunState,
    ) -> Option<Arc<HashMap<String, String>>> {
        if let Some(rates) = state.published.get(base) {
            return Some(Arc::clone(rates));
        }
        if state.refused.contains(base) {
            state.result.skipped_businesses += 1;
            return None;
        }
        if state.failed.contains(base) {
            return None;
        }
        match self.source.latest(base).await {
            Ok(rates) => {
                let rates = Arc::new(rates);
                state.published.insert(base.to_string(), Arc::clone(&rates));
                Some(rates)
            }
            Err(CurrencyError::BaseRefused(_)) => {
                state.refused.insert(base.to_string());
                state.result.refused_bases += 1;
                state.result.skipped_businesses += 1;
                eprintln!(
                    "Exchange rate source does not publish this base currency base={base} error={}",
                    CurrencyError::BaseRefused(base.to_string())
                );
                None
            }
            Err(error) => {
                state.failed.insert(base.to_string());
                state.result.failures += 1;
                eprintln!("Exchange rate source failed base={base} error={error}");
                None
            }
        }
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
        let result = refresher.refresh().await.unwrap();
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
                stored: 5,
                updated: 4,
                skipped: 1,
                refused_bases: 0,
                skipped_businesses: 0,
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
        let result = refresher.refresh().await.unwrap();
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
        let result = refresher.refresh().await.unwrap();
        assert_eq!(result.failures, 1);
    }

    #[tokio::test]
    async fn a_base_the_source_refuses_is_skipped_without_failing_the_run() {
        let source = source(vec![("USD", vec![("LBP", "89500")])], &[], &["XYZ"]);
        let store = store(
            vec![(1, vec!["XYZ"]), (2, vec!["XYZ"]), (3, vec!["USD", "LBP"])],
            &[],
            &[],
        );
        let refresher = Refresher::new(store.clone(), source.clone());
        refresher.run().await.unwrap();
        let result = refresher.refresh().await.unwrap();
        assert_eq!(result.refused_bases, 1);
        assert_eq!(result.skipped_businesses, 2);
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
        let result = refresher.refresh().await.unwrap();
        assert_eq!(result.skipped, 10);
        assert_eq!(result.stored, 5);
        assert_eq!(result.failures, 0);
    }
}

//! The offline queues: cash sales taken while the server was unreachable,
//! register closes and cash movements. Persisted as JSON per business under
//! the app data directory and replayed oldest-first after reconnect.

use crate::store;
use rtylr_api::contracts::pos::orders::v1::CreateOrderRequest;
use rtylr_api::ApiError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    #[default]
    Pending,
    Syncing,
    Failed,
}

/// The money a queued sale already took. CreateOrder carries no amount, so the
/// tender is captured at checkout and replayed with the entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OfflineTender {
    pub payment_method: String,
    pub amount_paid: f64,
    pub local_order_id: String,
    /// A cash sale taken in more than one currency keeps what was handed
    /// over, the change and the till's rate for the drawer's currency, so the
    /// replay is valued at the rates of the moment it was taken. Empty for a
    /// sale in the drawer's currency alone, and for an entry queued before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cash_tendered: Vec<CashLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub change_given: Vec<CashLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_exchange_rate: Option<String>,
}

/// One currency of a sale's cash, at the rate the till had when it was taken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CashLine {
    pub currency: String,
    pub amount: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_rate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedOrder {
    pub id: String,
    pub business_id: i64,
    pub location_id: i64,
    pub session_id: i64,
    pub user_id: String,
    pub order: CreateOrderRequest,
    pub queued_at: String,
    pub retries: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub status: EntryStatus,
    pub tender: OfflineTender,
    /// Minted once when the sale was queued and reused by every replay, so a
    /// crash between charge and acknowledgement cannot charge twice.
    pub idempotency_key: String,
    /// Written before the charge: a replay after a crash charges this order
    /// instead of creating a second one.
    #[serde(default)]
    pub server_order_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CashAction {
    Drop,
    PaidOut,
    PaidIn,
    /// One currency changed for another inside the drawer; both sides are on
    /// the payload's `swap`.
    Swap,
}

/// A currency swap: one currency leaves the drawer and another comes in,
/// each at the rate the till had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwapPayload {
    /// Generated once per swap so a replay is never recorded twice.
    pub swap_key: String,
    pub out_currency: String,
    pub out_amount: f64,
    #[serde(default)]
    pub out_exchange_rate: Option<String>,
    pub in_currency: String,
    pub in_amount: f64,
    #[serde(default)]
    pub in_exchange_rate: Option<String>,
}

/// The cash counted in one of the drawer's other currencies at close.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurrencyCount {
    pub currency: String,
    pub counted: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CashPayload {
    pub branch_id: i64,
    pub terminal_id: i64,
    pub session_id: i64,
    pub employee_id: i64,
    pub amount: f64,
    pub reason: String,
    /// Generated once per entry so a replay is never recorded twice. Entries
    /// queued before it existed have none and use the legacy endpoints.
    #[serde(default)]
    pub client_entry_id: Option<String>,
    /// RFC 3339 time the cashier made the entry.
    #[serde(default)]
    pub occurred_at: Option<String>,
    /// The entry's currency; none means the location's own.
    #[serde(default)]
    pub currency: Option<String>,
    /// The rate the till used: how much of the currency one unit of the
    /// base buys (1 USD = 89500 LBP). Kept with a queued entry, so one
    /// replayed later still carries the rate the till had when the cash
    /// moved.
    #[serde(default)]
    pub exchange_rate: Option<String>,
    /// Set on, and only on, a currency swap.
    #[serde(default)]
    pub swap: Option<SwapPayload>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedCash {
    pub id: String,
    pub business_id: i64,
    pub action: CashAction,
    pub payload: CashPayload,
    pub queued_at: String,
    pub retries: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub status: EntryStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueuedClose {
    pub id: String,
    pub business_id: i64,
    pub session_id: i64,
    pub closing_float: f64,
    pub expected: f64,
    pub variance: f64,
    /// Counted in each of the drawer's other currencies; one left out was not
    /// counted. Closes queued before it existed have none.
    #[serde(default)]
    pub counts: Vec<CurrencyCount>,
    pub queued_at: String,
    pub retries: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub status: EntryStatus,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueData {
    /// Oldest first.
    pub orders: Vec<QueuedOrder>,
    pub cash: Vec<QueuedCash>,
    pub closes: Vec<QueuedClose>,
}

impl QueueData {
    pub fn total(&self) -> usize {
        self.orders.len() + self.cash.len() + self.closes.len()
    }

    /// Entries a crash left in `syncing` go back to `pending`.
    pub fn requeue_stalled(&mut self) {
        for o in &mut self.orders {
            if o.status == EntryStatus::Syncing {
                o.status = EntryStatus::Pending;
            }
        }
        for c in &mut self.cash {
            if c.status == EntryStatus::Syncing {
                c.status = EntryStatus::Pending;
            }
        }
        for c in &mut self.closes {
            if c.status == EntryStatus::Syncing {
                c.status = EntryStatus::Pending;
            }
        }
    }
}

/// The queue and the file it lives in; every mutation is written through.
pub struct QueueFile {
    path: Option<PathBuf>,
    pub data: QueueData,
}

pub type SharedQueue = Arc<parking_lot::Mutex<QueueFile>>;

impl QueueFile {
    pub fn load(path: PathBuf) -> Self {
        let data = store::read_json(&path).unwrap_or_default();
        Self {
            path: Some(path),
            data,
        }
    }

    /// Not persisted; for preview mode and tests.
    pub fn in_memory() -> Self {
        Self {
            path: None,
            data: QueueData::default(),
        }
    }

    pub fn save(&self) {
        if let Some(p) = &self.path {
            store::write_json(p, &self.data);
        }
    }

    pub fn push_order(&mut self, entry: QueuedOrder) {
        self.data.orders.push(entry);
        self.save();
    }

    pub fn push_cash(&mut self, entry: QueuedCash) {
        self.data.cash.push(entry);
        self.save();
    }

    pub fn push_close(&mut self, entry: QueuedClose) {
        self.data.closes.push(entry);
        self.save();
    }

    pub fn clear(&mut self) {
        self.data = QueueData::default();
        self.save();
    }
}

/// True when a failure may succeed later (no response, 5xx, 408, 429).
/// Definitive rejections must never be queued: they would fail forever.
pub fn is_retryable(e: &ApiError) -> bool {
    match e {
        ApiError::Network(_) => true,
        other => other
            .status()
            .is_none_or(|s| s >= 500 || s == 408 || s == 429),
    }
}

/// ProcessPayment answers 409 "already paid" for an order it settled; a
/// replay after a crash treats that as success.
pub fn is_already_paid(e: &ApiError) -> bool {
    e.status() == Some(409)
        && e.server_message()
            .is_some_and(|m| m.to_lowercase().contains("already paid"))
}

/// The server calls the replayer makes, so the drain can be tested.
pub trait Replayer {
    fn create_order(&self, order: &CreateOrderRequest) -> Result<i64, ApiError>;
    fn charge(&self, order_id: i64, tender: &OfflineTender, key: &str) -> Result<(), ApiError>;
    fn cash(&self, action: CashAction, payload: &CashPayload) -> Result<(), ApiError>;
    fn close_session(
        &self,
        session_id: i64,
        closing_float: f64,
        counts: &[CurrencyCount],
    ) -> Result<(), ApiError>;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DrainResult {
    pub attempted: usize,
    pub synced: usize,
    pub failed: usize,
}

impl DrainResult {
    fn add(&mut self, other: DrainResult) {
        self.attempted += other.attempted;
        self.synced += other.synced;
        self.failed += other.failed;
    }
}

fn error_text(e: &ApiError) -> String {
    rtylr_ui::error_message(e)
}

/// Replays queued entries for `business_id`, oldest first: sales, then cash
/// movements, then register closes (a close must land after the sales of
/// its shift). `include_failed` also retries entries marked failed.
pub fn drain(
    queue: &SharedQueue,
    api: &dyn Replayer,
    business_id: i64,
    include_failed: bool,
) -> DrainResult {
    let mut result = DrainResult::default();
    let eligible =
        |s: EntryStatus| s == EntryStatus::Pending || (include_failed && s == EntryStatus::Failed);
    let ids: Vec<String> = {
        let mut q = queue.lock();
        q.data.requeue_stalled();
        q.save();
        q.data
            .orders
            .iter()
            .filter(|o| o.business_id == business_id && eligible(o.status))
            .map(|o| o.id.clone())
            .collect()
    };
    for id in ids {
        result.add(replay_order(queue, api, &id));
    }

    let ids: Vec<String> = queue
        .lock()
        .data
        .cash
        .iter()
        .filter(|c| c.business_id == business_id && eligible(c.status))
        .map(|c| c.id.clone())
        .collect();
    for id in ids {
        let entry = {
            let mut q = queue.lock();
            let Some(e) = q.data.cash.iter_mut().find(|c| c.id == id) else {
                continue;
            };
            e.status = EntryStatus::Syncing;
            e.retries += 1;
            let e = e.clone();
            q.save();
            e
        };
        result.attempted += 1;
        let outcome = if entry.payload.session_id <= 0 {
            Err("missing register session".to_string())
        } else {
            api.cash(entry.action, &entry.payload)
                .map_err(|e| error_text(&e))
        };
        let mut q = queue.lock();
        match outcome {
            Ok(()) => {
                q.data.cash.retain(|c| c.id != id);
                result.synced += 1;
            }
            Err(msg) => {
                if let Some(e) = q.data.cash.iter_mut().find(|c| c.id == id) {
                    e.status = EntryStatus::Failed;
                    e.last_error = Some(msg);
                }
                result.failed += 1;
            }
        }
        q.save();
    }

    let ids: Vec<String> = queue
        .lock()
        .data
        .closes
        .iter()
        .filter(|c| c.business_id == business_id && eligible(c.status))
        .map(|c| c.id.clone())
        .collect();
    for id in ids {
        let entry = {
            let mut q = queue.lock();
            let Some(e) = q.data.closes.iter_mut().find(|c| c.id == id) else {
                continue;
            };
            e.status = EntryStatus::Syncing;
            e.retries += 1;
            let e = e.clone();
            q.save();
            e
        };
        result.attempted += 1;
        let outcome = if entry.session_id <= 0 {
            Err("missing register session".to_string())
        } else {
            api.close_session(entry.session_id, entry.closing_float, &entry.counts)
                .map_err(|e| error_text(&e))
        };
        let mut q = queue.lock();
        match outcome {
            Ok(()) => {
                q.data.closes.retain(|c| c.id != id);
                result.synced += 1;
            }
            Err(msg) => {
                if let Some(e) = q.data.closes.iter_mut().find(|c| c.id == id) {
                    e.status = EntryStatus::Failed;
                    e.last_error = Some(msg);
                }
                result.failed += 1;
            }
        }
        q.save();
    }
    result
}

/// Create (unless a previous attempt already did), record the server id,
/// then charge under the entry's own idempotency key.
fn replay_order(queue: &SharedQueue, api: &dyn Replayer, id: &str) -> DrainResult {
    let entry = {
        let mut q = queue.lock();
        let Some(e) = q.data.orders.iter_mut().find(|o| o.id == id) else {
            return DrainResult::default();
        };
        if e.status == EntryStatus::Syncing {
            return DrainResult::default();
        }
        e.status = EntryStatus::Syncing;
        e.retries += 1;
        if e.tender.amount_paid <= 0.0 {
            let lines: Vec<_> = e
                .order
                .items
                .iter()
                .map(|i| (i.unit_price, i.quantity, i.discount_pct, i.tax_rate))
                .collect();
            e.tender.amount_paid = crate::model::payload_total(&lines);
        }
        if e.idempotency_key.is_empty() {
            e.idempotency_key = crate::model::new_key();
        }
        let e = e.clone();
        q.save();
        e
    };
    let fail = |msg: String| {
        let mut q = queue.lock();
        if let Some(e) = q.data.orders.iter_mut().find(|o| o.id == id) {
            e.status = EntryStatus::Failed;
            e.last_error = Some(msg);
        }
        q.save();
        DrainResult {
            attempted: 1,
            synced: 0,
            failed: 1,
        }
    };
    let order_id = match entry.server_order_id {
        Some(oid) => oid,
        None => match api.create_order(&entry.order) {
            Ok(oid) if oid > 0 => {
                let mut q = queue.lock();
                if let Some(e) = q.data.orders.iter_mut().find(|o| o.id == id) {
                    e.server_order_id = Some(oid);
                }
                q.save();
                oid
            }
            Ok(_) => return fail("create order did not return an order id".into()),
            Err(e) => return fail(error_text(&e)),
        },
    };
    match api.charge(order_id, &entry.tender, &entry.idempotency_key) {
        Ok(()) => {}
        Err(e) if is_already_paid(&e) => {}
        Err(e) => return fail(error_text(&e)),
    }
    let mut q = queue.lock();
    q.data.orders.retain(|o| o.id != id);
    q.save();
    DrainResult {
        attempted: 1,
        synced: 1,
        failed: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        drain, is_retryable, CashAction, CashLine, CashPayload, CurrencyCount, EntryStatus,
        OfflineTender, QueueFile, QueuedClose, QueuedOrder, Replayer, SharedQueue,
    };
    use parking_lot::Mutex;
    use rtylr_api::contracts::pos::orders::v1::{CreateOrderItemInput, CreateOrderRequest};
    use rtylr_api::ApiError;
    use std::sync::Arc;

    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<String>>,
        fail_charge_once: Mutex<bool>,
        already_paid: bool,
    }

    impl Replayer for Fake {
        fn create_order(&self, order: &CreateOrderRequest) -> Result<i64, ApiError> {
            let mut log = self.log.lock();
            log.push(format!("create:{}", order.notes));
            Ok(100 + log.len() as i64)
        }
        fn charge(&self, order_id: i64, tender: &OfflineTender, key: &str) -> Result<(), ApiError> {
            self.log.lock().push(format!(
                "charge:{order_id}:{}:{}:{key}",
                tender.payment_method, tender.amount_paid
            ));
            let mut f = self.fail_charge_once.lock();
            if *f {
                *f = false;
                return Err(ApiError::Network("down".into()));
            }
            if self.already_paid {
                return Err(ApiError::Http {
                    status: 409,
                    message: Some("Order is already paid".into()),
                });
            }
            Ok(())
        }
        fn cash(&self, action: CashAction, p: &CashPayload) -> Result<(), ApiError> {
            self.log
                .lock()
                .push(format!("cash:{action:?}:{}", p.amount));
            Ok(())
        }
        fn close_session(
            &self,
            session_id: i64,
            _: f64,
            counts: &[CurrencyCount],
        ) -> Result<(), ApiError> {
            let mut log = self.log.lock();
            for c in counts {
                log.push(format!("count:{}:{}", c.currency, c.counted));
            }
            log.push(format!("close:{session_id}"));
            Ok(())
        }
    }

    fn order(id: &str, business: i64, note: &str) -> QueuedOrder {
        QueuedOrder {
            id: id.into(),
            business_id: business,
            location_id: 1,
            session_id: 7,
            user_id: "3".into(),
            order: CreateOrderRequest {
                notes: note.into(),
                items: vec![CreateOrderItemInput {
                    unit_price: 2.0,
                    quantity: 2.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            queued_at: "2026-12-10T10:00:00Z".into(),
            retries: 0,
            last_error: None,
            status: EntryStatus::Pending,
            tender: OfflineTender {
                payment_method: "cash".into(),
                amount_paid: 4.0,
                local_order_id: id.into(),
                ..Default::default()
            },
            idempotency_key: format!("key-{id}"),
            server_order_id: None,
        }
    }

    fn shared(q: QueueFile) -> SharedQueue {
        Arc::new(Mutex::new(q))
    }

    #[test]
    fn replays_oldest_first_and_closes_after_sales() {
        let mut q = QueueFile::in_memory();
        q.push_close(QueuedClose {
            id: "c1".into(),
            business_id: 1,
            session_id: 7,
            closing_float: 50.0,
            expected: 50.0,
            variance: 0.0,
            counts: Vec::new(),
            queued_at: String::new(),
            retries: 0,
            last_error: None,
            status: EntryStatus::Pending,
        });
        q.push_order(order("a", 1, "first"));
        q.push_order(order("b", 1, "second"));
        q.push_order(order("other", 2, "other business"));
        let q = shared(q);
        let api = Fake::default();
        let r = drain(&q, &api, 1, false);
        assert_eq!(r.synced, 3);
        let log = api.log.lock().clone();
        assert_eq!(log[0], "create:first");
        assert_eq!(log[1], "charge:101:cash:4:key-a");
        assert_eq!(log[2], "create:second");
        assert_eq!(log.last().map(String::as_str), Some("close:7"));
        assert_eq!(
            q.lock().data.orders.len(),
            1,
            "another business's sale stays queued"
        );
    }

    #[test]
    fn a_failed_charge_keeps_the_server_order_and_key_for_the_retry() {
        let q = shared({
            let mut q = QueueFile::in_memory();
            q.push_order(order("a", 1, "sale"));
            q
        });
        let api = Fake {
            fail_charge_once: Mutex::new(true),
            ..Default::default()
        };
        let r = drain(&q, &api, 1, false);
        assert_eq!(r.failed, 1);
        {
            let g = q.lock();
            let e = &g.data.orders[0];
            assert_eq!(e.status, EntryStatus::Failed);
            assert_eq!(e.server_order_id, Some(101));
        }
        // Pending-only drains skip failed entries; an explicit sync retries them.
        assert_eq!(drain(&q, &api, 1, false).attempted, 0);
        let r = drain(&q, &api, 1, true);
        assert_eq!(r.synced, 1);
        let log = api.log.lock().clone();
        assert_eq!(
            log.iter().filter(|l| l.starts_with("create")).count(),
            1,
            "never creates the sale twice"
        );
        assert_eq!(log[1], log[2], "the retry reuses the same order and key");
    }

    #[test]
    fn already_paid_counts_as_synced_and_stalled_entries_resume() {
        let q = shared({
            let mut q = QueueFile::in_memory();
            let mut e = order("a", 1, "sale");
            e.status = EntryStatus::Syncing;
            e.server_order_id = Some(55);
            q.push_order(e);
            q
        });
        let api = Fake {
            already_paid: true,
            ..Default::default()
        };
        assert_eq!(drain(&q, &api, 1, false).synced, 1);
        assert!(q.lock().data.orders.is_empty());
    }

    #[test]
    fn queue_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("rtylr-pos-test-{}", crate::model::new_key()));
        let path = dir.join("queue.json");
        let mut q = QueueFile::load(path.clone());
        q.push_order(order("a", 1, "persisted"));
        let reloaded = QueueFile::load(path);
        assert_eq!(reloaded.data.orders.len(), 1);
        assert_eq!(reloaded.data.orders[0].order.notes, "persisted");
        assert_eq!(reloaded.data.orders[0].idempotency_key, "key-a");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_transport_failures_are_retryable() {
        assert!(is_retryable(&ApiError::Network("x".into())));
        assert!(is_retryable(&ApiError::Http {
            status: 503,
            message: None
        }));
        assert!(is_retryable(&ApiError::Http {
            status: 429,
            message: None
        }));
        assert!(!is_retryable(&ApiError::Http {
            status: 400,
            message: None
        }));
        assert!(!is_retryable(&ApiError::Forbidden(None)));
    }

    #[test]
    fn a_queued_close_replays_the_count_of_each_currency() {
        let mut q = QueueFile::in_memory();
        q.push_close(QueuedClose {
            id: "c1".into(),
            business_id: 1,
            session_id: 7,
            closing_float: 79.5,
            expected: 80.0,
            variance: -0.5,
            counts: vec![
                CurrencyCount {
                    currency: "LBP".into(),
                    counted: 890000.0,
                },
                CurrencyCount {
                    currency: "KWD".into(),
                    counted: 3.075,
                },
            ],
            queued_at: String::new(),
            retries: 0,
            last_error: None,
            status: EntryStatus::Pending,
        });
        let q = shared(q);
        let api = Fake::default();
        assert_eq!(drain(&q, &api, 1, false).synced, 1);
        assert_eq!(
            api.log.lock().clone(),
            vec!["count:LBP:890000", "count:KWD:3.075", "close:7"]
        );
    }

    #[test]
    fn closes_queued_before_counts_existed_still_load() {
        let old = r#"{"id":"c1","business_id":1,"session_id":7,"closing_float":50.0,"expected":50.0,"variance":0.0,"queued_at":"","retries":0}"#;
        let c: QueuedClose = serde_json::from_str(old).expect("old close loads");
        assert!(c.counts.is_empty());
    }

    #[test]
    fn a_tender_queued_before_cash_lines_still_reads() {
        let old = r#"{"payment_method":"cash","amount_paid":4.0,"local_order_id":"local-1"}"#;
        let tender: OfflineTender = serde_json::from_str(old).expect("old tender");
        assert!(tender.cash_tendered.is_empty());
        assert!(tender.change_given.is_empty());
        assert_eq!(tender.order_exchange_rate, None);
        // And one without lines is written as before.
        assert_eq!(serde_json::to_string(&tender).expect("write"), old);
    }

    #[test]
    fn a_tender_keeps_its_cash_lines_across_a_restart() {
        let tender = OfflineTender {
            payment_method: "cash".into(),
            amount_paid: 10.0,
            local_order_id: "local-3".into(),
            cash_tendered: vec![CashLine {
                currency: "LBP".into(),
                amount: 1_000_000.0,
                exchange_rate: Some("89500".into()),
            }],
            change_given: vec![CashLine {
                currency: "USD".into(),
                amount: 1.17,
                exchange_rate: None,
            }],
            order_exchange_rate: None,
        };
        let written = serde_json::to_string(&tender).expect("write");
        let read: OfflineTender = serde_json::from_str(&written).expect("read");
        assert_eq!(read, tender);
    }
}

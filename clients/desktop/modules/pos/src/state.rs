//! The register's shared state: terminal assignment, signed-in operator,
//! register session, cart, local drawer/receipts and the offline queues.
//! One `Pos` entity per business, held in a global; every POS screen
//! observes it.

use crate::config::{PosConfig, TerminalContext};
use crate::local::LocalData;
use crate::queue::{self, QueueFile, SharedQueue};
use crate::store;
use rtylr_api::contracts::pos::menu_item::v1::{MenuItem, MenuItemServiceClient};
use rtylr_api::contracts::pos::session::v1::SessionServiceClient;
use rtylr_api::contracts::pos::settings::v1::{POSBusinessSettings, SettingsServiceClient};
use rtylr_api::contracts::pos::terminal::v1::{HeartbeatTerminalRequest, TerminalServiceClient};
use rtylr_api::{ApiError, Client};
use rtylr_ui::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Debug builds only, like the shell's preview: a synthetic terminal and
/// operator so register layouts can be checked without a session.
/// `RTYLR_POS_GATE=location|pin|register` shows that gate instead.
pub fn preview() -> bool {
    cfg!(debug_assertions) && std::env::var_os("RTYLR_PREVIEW").is_some()
}

fn preview_gate() -> String {
    std::env::var("RTYLR_POS_GATE").unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Employee {
    /// Team user id behind the PIN.
    pub user_id: i64,
    pub pos_user_id: i64,
    pub location_id: i64,
    pub name: String,
    pub role: String,
    pub can_void: bool,
    pub can_refund: bool,
    pub can_open_drawer: bool,
    pub can_apply_discount: bool,
    /// 0 = no limit.
    pub max_discount_pct: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveSession {
    pub id: i64,
    pub opening_float: f64,
    pub opened_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Register {
    Unknown,
    Checking,
    Open(ActiveSession),
    None,
    /// The lookup could not reach the server; selling continues offline.
    Unreachable,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Gate {
    Loading,
    Location,
    Settings(ApiError),
    Pin,
    CheckingRegister,
    OpenRegister,
}

pub struct Pos {
    pub config: PosConfig,
    pub business_id: i64,
    pub business_name: String,
    /// Portal user id; register sessions belong to it (`staff_id`).
    pub user_id: i64,
    pub preview: bool,
    pub server: Loadable<POSBusinessSettings>,
    pub employee: Option<Employee>,
    pub register: Register,
    pub local: LocalData,
    local_path: Option<PathBuf>,
    pub queue: SharedQueue,
    pub online: bool,
    pub syncing: Arc<AtomicBool>,
    pub catalog: Loadable<Vec<MenuItem>>,
    pub help_open: bool,
    pub palette_open: bool,
    last_activity: Instant,
    settings_task: Option<Task<()>>,
    register_task: Option<Task<()>>,
    catalog_task: Option<Task<()>>,
    sync_task: Option<Task<()>>,
    _loops: Vec<Task<()>>,
}

struct PosGlobal(Entity<Pos>);
impl Global for PosGlobal {}

fn current_business(cx: &App) -> (i64, String, i64) {
    match user(cx) {
        Some(u) => (u.business_id.get(), u.business_name.clone(), u.id.get()),
        None => (client(cx).pinned_business_id().unwrap_or(0), String::new(), 0),
    }
}

/// The register state for the signed-in business, created on first use and
/// rebuilt when the business changes.
pub fn pos(cx: &mut App) -> Entity<Pos> {
    let (business, name, uid) = current_business(cx);
    if let Some(g) = cx.try_global::<PosGlobal>() {
        let p = g.0.clone();
        if p.read(cx).business_id == business && p.read(cx).user_id == uid {
            return p;
        }
    }
    let entity = cx.new(|cx| Pos::new(business, name, uid, cx));
    cx.set_global(PosGlobal(entity.clone()));
    entity
}

fn settings_cache_path(business: i64) -> PathBuf {
    store::dir().join(format!("settings-{business}.json"))
}

impl Pos {
    fn new(business_id: i64, business_name: String, user_id: i64, cx: &mut Context<Self>) -> Self {
        let preview = preview();
        let mut config: PosConfig = settings(cx).module("pos");
        if config.device_id.is_empty() {
            config.device_id = format!("pos-{}", crate::model::new_key());
            let c = config.clone();
            rtylr_ui::state::update_settings(cx, |s| s.set_module("pos", &c));
        }
        if config.terminal.as_ref().is_some_and(|t| t.business_id != business_id) {
            config.terminal = None;
        }
        let queue = if preview { QueueFile::in_memory() } else { QueueFile::load(store::queue_path(business_id)) };
        let mut pos = Pos {
            config,
            business_id,
            business_name,
            user_id,
            preview,
            server: Loadable::Idle,
            employee: None,
            register: Register::Unknown,
            local: LocalData::default(),
            local_path: None,
            queue: Arc::new(parking_lot::Mutex::new(queue)),
            online: true,
            syncing: Arc::new(AtomicBool::new(false)),
            catalog: Loadable::Idle,
            help_open: false,
            palette_open: false,
            last_activity: Instant::now(),
            settings_task: None,
            register_task: None,
            catalog_task: None,
            sync_task: None,
            _loops: vec![],
        };
        if preview {
            pos.setup_preview();
        } else {
            pos.employee = store::read_json(&store::employee_path(business_id));
            pos.load_local();
            pos.load_server_settings(cx);
        }
        pos.start_loops(cx);
        pos
    }

    fn setup_preview(&mut self) {
        let gate = preview_gate();
        self.server = Loadable::Ready(POSBusinessSettings {
            business_profile: "restaurant".into(),
            features: crate::config::profile_defaults("restaurant"),
            receipt_footer: "Thank you!".into(),
            ..Default::default()
        });
        if gate != "location" {
            self.config.terminal = Some(TerminalContext {
                business_id: self.business_id,
                location_id: 1,
                location_name: "Downtown".into(),
                terminal_id: 1,
                terminal_name: "Register 1".into(),
            });
        }
        if gate != "pin" && gate != "location" {
            self.employee = Some(Employee {
                user_id: 1,
                name: "Preview Cashier".into(),
                role: "manager".into(),
                can_void: true,
                can_refund: true,
                can_open_drawer: true,
                can_apply_discount: true,
                ..Default::default()
            });
        }
        self.register = if gate == "register" {
            Register::None
        } else {
            Register::Open(ActiveSession { id: 1, opening_float: 100.0, opened_at: String::new() })
        };
        self.local.drawer.open(100.0);
    }

    // ---- Persistence ------------------------------------------------------

    fn load_local(&mut self) {
        self.local_path = self.config.terminal.as_ref().map(|t| store::local_path(self.business_id, t.location_id));
        self.local = self.local_path.as_ref().and_then(|p| store::read_json(p)).unwrap_or_default();
    }

    pub fn save_local(&self) {
        if let Some(p) = &self.local_path {
            store::write_json(p, &self.local);
        }
    }

    pub fn save_config(&self, cx: &mut App) {
        let c = self.config.clone();
        rtylr_ui::state::update_settings(cx, |s| s.set_module("pos", &c));
    }

    fn save_employee(&self) {
        if self.preview {
            return;
        }
        let path = store::employee_path(self.business_id);
        match &self.employee {
            Some(e) => store::write_json(&path, e),
            None => store::remove(&path),
        }
    }

    // ---- Accessors --------------------------------------------------------

    pub fn terminal(&self) -> Option<&TerminalContext> {
        self.config.terminal.as_ref()
    }

    pub fn location_id(&self) -> i64 {
        self.terminal().map(|t| t.location_id).unwrap_or(0)
    }

    pub fn features(&self) -> rtylr_api::contracts::pos::settings::v1::POSFeatureSettings {
        self.server.ready().map(|s| s.features.clone()).unwrap_or_default()
    }

    pub fn feature(&self, f: crate::config::Feature) -> bool {
        crate::config::feature_on(&self.features(), f)
    }

    pub fn profile(&self) -> String {
        self.server.ready().map(|s| s.business_profile.clone()).unwrap_or_default()
    }

    pub fn receipt_footer(&self) -> String {
        self.server.ready().map(|s| s.receipt_footer.clone()).unwrap_or_default()
    }

    pub fn currency(&self) -> String {
        self.config.currency.clone()
    }

    pub fn money(&self, v: f64) -> String {
        format::money(v, &self.config.currency)
    }

    pub fn session(&self) -> Option<&ActiveSession> {
        match &self.register {
            Register::Open(s) => Some(s),
            _ => None,
        }
    }

    /// The open session, or the one this drawer last knew while offline.
    pub fn session_id_hint(&self) -> Option<i64> {
        self.session().map(|s| s.id).or(self.local.drawer.session_id)
    }

    pub fn queued_count(&self) -> usize {
        self.queue.lock().data.total()
    }

    pub fn gate(&self, needs_session: bool) -> Option<Gate> {
        if self.terminal().is_none() {
            return Some(Gate::Location);
        }
        match &self.server {
            Loadable::Idle | Loadable::Loading => return Some(Gate::Loading),
            Loadable::Failed(e) => return Some(Gate::Settings(e.clone())),
            Loadable::Ready(_) => {}
        }
        if self.employee.is_none() {
            return Some(Gate::Pin);
        }
        match self.register {
            Register::Unknown | Register::Checking => Some(Gate::CheckingRegister),
            Register::None if needs_session => Some(Gate::OpenRegister),
            _ => None,
        }
    }

    // ---- Terminal and operator ----------------------------------------------

    pub fn set_terminal(&mut self, ctx: TerminalContext, cx: &mut Context<Self>) {
        self.config.terminal = Some(ctx);
        self.save_config(cx);
        self.employee = None;
        self.save_employee();
        self.register = Register::Unknown;
        self.catalog = Loadable::Idle;
        self.load_local();
        cx.notify();
    }

    pub fn clear_terminal(&mut self, cx: &mut Context<Self>) {
        self.save_local();
        self.config.terminal = None;
        self.save_config(cx);
        self.employee = None;
        self.save_employee();
        self.register = Register::Unknown;
        self.local = LocalData::default();
        self.local_path = None;
        cx.notify();
    }

    pub fn sign_in(&mut self, employee: Employee, cx: &mut Context<Self>) {
        self.employee = Some(employee);
        self.save_employee();
        self.last_activity = Instant::now();
        self.register = Register::Unknown;
        self.check_register(cx);
        cx.notify();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.employee = None;
        self.save_employee();
        self.help_open = false;
        self.palette_open = false;
        cx.notify();
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    // ---- Server state -------------------------------------------------------

    pub fn load_server_settings(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        self.server = Loadable::Loading;
        let business = self.business_id;
        self.settings_task = Some(spawn_api(
            cx,
            move |c| {
                let path = settings_cache_path(business);
                match SettingsServiceClient(c).get_pos_settings() {
                    Ok(res) => {
                        store::write_json(&path, &res.settings);
                        Ok(res.settings)
                    }
                    Err(e) if queue::is_retryable(&e) => store::read_json(&path).ok_or(e),
                    Err(e) => Err(e),
                }
            },
            |this, res, cx| {
                this.online = !matches!(&res, Err(ApiError::Network(_)));
                this.server = res.into();
                if this.employee.is_some() {
                    this.check_register(cx);
                }
            },
        ));
        cx.notify();
    }

    pub fn apply_server_settings(&mut self, s: POSBusinessSettings, cx: &mut Context<Self>) {
        store::write_json(&settings_cache_path(self.business_id), &s);
        self.server = Loadable::Ready(s);
        cx.notify();
    }

    /// Looks up this user's open register session, as the web's
    /// `resolveOpenSessionId` does.
    pub fn check_register(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        if matches!(self.register, Register::Unknown) {
            self.register = Register::Checking;
        }
        let uid = self.user_id;
        self.register_task = Some(spawn_api(
            cx,
            move |c| find_open_session(c, uid),
            |this, res, cx| {
                this.apply_session_lookup(res);
                cx.notify();
            },
        ));
    }

    pub fn apply_session_lookup(&mut self, res: Result<Option<ActiveSession>, ApiError>) {
        match res {
            Ok(Some(s)) => {
                self.online = true;
                self.local.drawer.sync_session(s.id, Some(s.opening_float));
                self.save_local();
                self.register = Register::Open(s);
            }
            Ok(None) => {
                self.online = true;
                self.register = Register::None;
            }
            Err(e) => {
                if e.is_offline() {
                    self.online = false;
                }
                if !matches!(self.register, Register::Open(_)) {
                    self.register = Register::Unreachable;
                }
            }
        }
    }

    pub fn ensure_catalog(&mut self, cx: &mut Context<Self>) {
        if matches!(self.catalog, Loadable::Idle) {
            self.reload_catalog(cx);
        }
    }

    pub fn reload_catalog(&mut self, cx: &mut Context<Self>) {
        self.catalog = Loadable::Loading;
        self.catalog_task = Some(spawn_api(
            cx,
            |c| MenuItemServiceClient(c).list_pos_catalog().map(|r| r.items),
            |this, res, _| {
                if let Err(e) = &res {
                    this.online = !e.is_offline();
                }
                this.catalog = res.into();
            },
        ));
        cx.notify();
    }

    // ---- Offline queue ------------------------------------------------------

    /// Replays the queues in the background. `include_failed` is the manual
    /// "sync all"; the automatic drain retries pending entries only.
    pub fn sync(&mut self, include_failed: bool, cx: &mut Context<Self>) -> bool {
        if self.preview || self.syncing.swap(true, Ordering::SeqCst) {
            return false;
        }
        let queue = self.queue.clone();
        let business = self.business_id;
        let flag = self.syncing.clone();
        let client = client(cx);
        self.sync_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let r = queue::drain(&queue, &crate::api::LiveReplayer(client), business, include_failed);
                    flag.store(false, Ordering::SeqCst);
                    r
                })
                .await;
            let _ = this.update(cx, |pos, cx| {
                if result.synced > 0 {
                    pos.online = true;
                }
                cx.notify();
            });
        }));
        cx.notify();
        true
    }

    fn has_pending(&self) -> bool {
        let q = self.queue.lock();
        let b = self.business_id;
        q.data.orders.iter().any(|o| o.business_id == b && o.status == queue::EntryStatus::Pending)
            || q.data.cash.iter().any(|o| o.business_id == b && o.status == queue::EntryStatus::Pending)
            || q.data.closes.iter().any(|o| o.business_id == b && o.status == queue::EntryStatus::Pending)
    }

    /// Heartbeat (doubling as the connectivity probe), queue drain on
    /// reconnect, and auto sign-out after inactivity.
    fn start_loops(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        let tick = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(15)).await;
            let Ok(Some(terminal)) = this.update(cx, |pos, cx| {
                pos.auto_logout(cx);
                if pos.has_pending() && pos.online {
                    pos.sync(false, cx);
                }
                pos.terminal().map(|t| t.terminal_id)
            }) else {
                if this.upgrade().is_none() {
                    break;
                }
                continue;
            };
            let Ok(c) = this.update(cx, |_, cx| client(cx)) else { break };
            let res = cx
                .background_spawn(async move {
                    TerminalServiceClient(&c).heartbeat_terminal(&HeartbeatTerminalRequest { terminal_id: terminal.into() })
                })
                .await;
            let _ = this.update(cx, |pos, cx| {
                let was_online = pos.online;
                match res {
                    Ok(_) => pos.online = true,
                    Err(ApiError::NotFound(_)) => {
                        // The terminal was removed server-side; pick another.
                        pos.online = true;
                        pos.clear_terminal(cx);
                    }
                    Err(e) => pos.online = !e.is_offline(),
                }
                if pos.online && !was_online {
                    if matches!(pos.register, Register::Unreachable) {
                        pos.check_register(cx);
                    }
                    if pos.has_pending() {
                        pos.sync(false, cx);
                    }
                }
                cx.notify();
            });
            // Heartbeats every ~60s; the 15s tick above keeps auto-logout timely.
            for _ in 0..3 {
                cx.background_executor().timer(Duration::from_secs(15)).await;
                if this.update(cx, |pos, cx| pos.auto_logout(cx)).is_err() {
                    return;
                }
            }
        });
        self._loops.push(tick);
    }

    fn auto_logout(&mut self, cx: &mut Context<Self>) {
        let minutes = self.config.auto_logout_minutes;
        if minutes > 0 && self.employee.is_some() && self.last_activity.elapsed() > Duration::from_secs(minutes as u64 * 60) {
            self.sign_out(cx);
        }
    }
}

/// Blocking: this user's open session, if any.
pub fn find_open_session(c: &Client, staff_id: i64) -> Result<Option<ActiveSession>, ApiError> {
    let res = SessionServiceClient(c).list_sessions()?;
    Ok(res
        .sessions
        .into_iter()
        .find(|s| staff_id > 0 && s.status == "open" && s.staff_id.map(|x| x.get()) == Some(staff_id) && s.id.get() > 0)
        .map(|s| ActiveSession { id: s.id.get(), opening_float: s.opening_float.max(0.0), opened_at: s.opened_at }))
}

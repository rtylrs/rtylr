//! The tenant's HR company config (`GET /hr/config`). Every HR screen except
//! the setup wizard waits for it, as the web's `HRConfigRoute` does, and the
//! sidebar reads the cached copy for its feature toggles.

use crate::json;
use parking_lot::RwLock;
use rtylr_ui::prelude::*;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HrConfig {
    pub company_name: String,
    pub default_currency: String,
    pub default_timezone: String,
    pub time_tracking_model: String,
    pub timesheet_period: String,
    pub payroll_period: String,
    pub payroll_gross_model: String,
    pub setup_completed_at: i64,
    pub clock_in_methods: Vec<String>,
    pub subscribed_apps: Vec<String>,
    pub directory_enabled: bool,
    pub equipment_enabled: bool,
    pub payroll_enabled: Option<bool>,
    pub payroll_configured: Option<bool>,
    pub raw: Value,
}

impl HrConfig {
    pub fn from_json(v: &Value) -> Self {
        Self {
            company_name: json::str(v, "company_name"),
            default_currency: json::str(v, "default_currency"),
            default_timezone: json::str(v, "default_timezone"),
            time_tracking_model: json::str(v, "time_tracking_model"),
            timesheet_period: json::str(v, "timesheet_period"),
            payroll_period: json::str(v, "payroll_period"),
            payroll_gross_model: json::str(v, "payroll_gross_model"),
            setup_completed_at: json::i64(v, "setup_completed_at"),
            clock_in_methods: json::strings(v, "clock_in_methods"),
            subscribed_apps: json::strings(v, "subscribed_apps"),
            directory_enabled: json::bool(v, "directory_enabled"),
            equipment_enabled: json::bool(v, "equipment_enabled"),
            payroll_enabled: json::bool_like(v, "payroll_enabled"),
            payroll_configured: json::bool_like(v, "payroll_configured"),
            raw: v.clone(),
        }
    }

    /// Only the wizard's final step writes `setup_completed_at`.
    pub fn setup_complete(&self) -> bool {
        self.setup_completed_at > 0
    }

    pub fn payroll_configured(&self) -> bool {
        if self.payroll_enabled == Some(false) || self.payroll_configured == Some(false) {
            return false;
        }
        if self.payroll_enabled == Some(true) && self.payroll_configured == Some(true) {
            return true;
        }
        !self.payroll_period.is_empty()
    }

    /// Time logging needs an explicit model; the backend never defaults it.
    pub fn time_logging_enabled(&self) -> bool {
        matches!(self.time_tracking_model.as_str(), "time_logging" | "both")
    }

    /// Attendance is shown unless the model is explicitly time logging only.
    pub fn attendance_enabled(&self) -> bool {
        let m = if self.time_tracking_model.is_empty() {
            "both"
        } else {
            self.time_tracking_model.as_str()
        };
        matches!(m, "attendance" | "both")
    }

    pub fn currency(&self) -> &str {
        if self.default_currency.is_empty() {
            "USD"
        } else {
            &self.default_currency
        }
    }
}

/// Business id → config, so a business switch never shows the old tenant's.
static CACHE: RwLock<Option<(Option<i64>, HrConfig)>> = RwLock::new(None);

pub fn cached() -> Option<HrConfig> {
    CACHE.read().as_ref().map(|(_, c)| c.clone())
}

fn cached_for(business: Option<i64>) -> Option<HrConfig> {
    CACHE
        .read()
        .as_ref()
        .filter(|(b, _)| *b == business)
        .map(|(_, c)| c.clone())
}

pub fn store(business: Option<i64>, config: HrConfig) {
    *CACHE.write() = Some((business, config));
}

pub fn invalidate() {
    *CACHE.write() = None;
}

pub fn currency() -> String {
    cached()
        .map(|c| c.currency().to_string())
        .unwrap_or_else(|| "USD".into())
}

pub fn fetch(c: &rtylr_api::Client) -> Result<HrConfig, ApiError> {
    let v = contracts::hr::compat::v1::CompatibilityServiceClient(c).get_config()?;
    Ok(HrConfig::from_json(
        json::get(&v, "config").unwrap_or(&Value::Null),
    ))
}

// Sidebar predicates read the cache; before it loads the items stay hidden,
// matching the web, which renders none of them until the config arrives.
pub fn nav_payroll(a: Option<&rtylr_core::access::EffectiveAccess>) -> bool {
    rtylr_core::access::can(a, "hr:payroll:view")
        && cached().is_some_and(|c| c.payroll_configured())
}

pub fn nav_time_logging(a: Option<&rtylr_core::access::EffectiveAccess>) -> bool {
    rtylr_core::access::has_app(a, "hr") && cached().is_some_and(|c| c.time_logging_enabled())
}

pub fn nav_attendance(a: Option<&rtylr_core::access::EffectiveAccess>) -> bool {
    rtylr_core::access::has_app(a, "hr") && cached().is_none_or(|c| c.attendance_enabled())
}

pub fn nav_equipment(a: Option<&rtylr_core::access::EffectiveAccess>) -> bool {
    rtylr_core::access::has_app(a, "hr") && cached().is_some_and(|c| c.equipment_enabled)
}

fn preview() -> bool {
    cfg!(debug_assertions) && std::env::var_os("RTYLR_PREVIEW").is_some()
}

fn preview_config() -> HrConfig {
    HrConfig {
        setup_completed_at: 1,
        time_tracking_model: "both".into(),
        payroll_period: "monthly".into(),
        equipment_enabled: true,
        ..Default::default()
    }
}

pub type Build = Box<dyn FnOnce(&RouteMatch, &mut Window, &mut App) -> AnyView>;

/// Waits for the config, sends an unfinished tenant to `/hr/setup` and a
/// disabled feature back to `/hr`, then builds the page.
pub struct Gate {
    route: RouteMatch,
    state: Loadable<HrConfig>,
    feature: Option<fn(&HrConfig) -> bool>,
    build: Option<Build>,
    page: Option<AnyView>,
    _task: Option<Task<()>>,
}

impl Gate {
    fn new(
        route: RouteMatch,
        feature: Option<fn(&HrConfig) -> bool>,
        build: Build,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            route,
            state: Loadable::Idle,
            feature,
            build: Some(build),
            page: None,
            _task: None,
        };
        let business = client(cx).pinned_business_id();
        match cached_for(business) {
            Some(c) => this.ready(c, window, cx),
            None => this.load(window, cx),
        }
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state = Loadable::Loading;
        let business = client(cx).pinned_business_id();
        self._task = Some(spawn_api_in(
            window,
            cx,
            fetch,
            move |this, r, window, cx| match r {
                Ok(c) => {
                    store(business, c.clone());
                    this.ready(c, window, cx);
                }
                // Debug preview has no session; show the page's own states
                // instead of stopping every screen at the config error.
                Err(_) if preview() => {
                    store(business, preview_config());
                    this.ready(preview_config(), window, cx);
                }
                Err(e) => this.state = Loadable::Failed(e),
            },
        ));
    }

    fn ready(&mut self, c: HrConfig, window: &mut Window, cx: &mut Context<Self>) {
        let redirect = if !c.setup_complete() {
            Some("/hr/setup")
        } else if self.feature.is_some_and(|f| !f(&c)) {
            Some("/hr")
        } else {
            None
        };
        self.state = Loadable::Ready(c);
        if let Some(to) = redirect {
            cx.defer(move |cx| router::replace(to, cx));
            return;
        }
        if let Some(build) = self.build.take() {
            self.page = Some(build(&self.route, window, cx));
        }
    }
}

impl Render for Gate {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(page) = &self.page {
            return div().size_full().child(page.clone()).into_any_element();
        }
        match &self.state {
            Loadable::Failed(e) => {
                let retry = cx.listener(|this, _, window, cx| this.load(window, cx));
                v_flex()
                    .size_full()
                    .justify_center()
                    .child(widgets::muted(t("hrSetup.statusError"), cx).text_center())
                    .child(widgets::error_state(e, retry, cx))
                    .into_any_element()
            }
            _ => widgets::loading_state(cx).into_any_element(),
        }
    }
}

pub fn gated(
    m: &RouteMatch,
    window: &mut Window,
    cx: &mut App,
    build: impl FnOnce(&RouteMatch, &mut Window, &mut App) -> AnyView + 'static,
) -> AnyView {
    let route = m.clone();
    cx.new(|cx| Gate::new(route, None, Box::new(build), window, cx))
        .into()
}

pub fn gated_feature(
    m: &RouteMatch,
    window: &mut Window,
    cx: &mut App,
    feature: fn(&HrConfig) -> bool,
    build: impl FnOnce(&RouteMatch, &mut Window, &mut App) -> AnyView + 'static,
) -> AnyView {
    let route = m.clone();
    cx.new(|cx| Gate::new(route, Some(feature), Box::new(build), window, cx))
        .into()
}

#[cfg(test)]
mod tests {
    use super::HrConfig;
    use serde_json::json;

    #[test]
    fn setup_completion_needs_a_positive_timestamp() {
        for (raw, done) in [
            (json!("0"), false),
            (json!(""), false),
            (json!(null), false),
            (json!("1700000000"), true),
        ] {
            let c = HrConfig::from_json(&json!({ "setup_completed_at": raw }));
            assert_eq!(c.setup_complete(), done);
        }
    }

    #[test]
    fn payroll_needs_a_period_unless_flags_say_otherwise() {
        assert!(!HrConfig::from_json(&json!({})).payroll_configured());
        assert!(HrConfig::from_json(&json!({"payroll_period": "monthly"})).payroll_configured());
        assert!(!HrConfig::from_json(
            &json!({"payroll_period": "monthly", "payroll_enabled": "false"})
        )
        .payroll_configured());
        assert!(HrConfig::from_json(
            &json!({"payroll_enabled": true, "payroll_configured": "true"})
        )
        .payroll_configured());
    }

    #[test]
    fn time_tracking_models() {
        let none = HrConfig::from_json(&json!({}));
        assert!(!none.time_logging_enabled());
        assert!(none.attendance_enabled());
        let logging = HrConfig::from_json(&json!({"time_tracking_model": "time_logging"}));
        assert!(logging.time_logging_enabled());
        assert!(!logging.attendance_enabled());
        let eq = HrConfig::from_json(&json!({"equipment_enabled": "true"}));
        assert!(eq.equipment_enabled);
    }
}

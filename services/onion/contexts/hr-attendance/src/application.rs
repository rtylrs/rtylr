use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime, Utc};
use onion_hr_core::application::CoreService;
use onion_platform::tenant::TenantResolver;

use crate::domain::{
    is_valid_clock_in_method, AttendanceConfig, AttendanceError, AttendanceRecord,
    ListAttendanceParams, LocationCoordinates, CLOCK_IN_METHOD_APP, CLOCK_IN_METHOD_FACIAL,
    CLOCK_IN_METHOD_GPS, CLOCK_IN_METHOD_PIN, CLOCK_IN_METHOD_QR,
};

#[async_trait]
pub trait AttendanceRepository: Send + Sync {
    async fn create_attendance_record(
        &self,
        business_id: i64,
        record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError>;
    async fn get_active_clock_in(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<Option<AttendanceRecord>, AttendanceError>;
    async fn get_attendance_config(
        &self,
        business_id: i64,
    ) -> Result<Option<AttendanceConfig>, AttendanceError>;
    async fn get_employee_pin_hash(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<String, AttendanceError>;
    async fn set_employee_pin_hash(
        &self,
        business_id: i64,
        employee_id: i64,
        hash: &str,
    ) -> Result<(), AttendanceError>;
    async fn get_location_coordinates(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Option<LocationCoordinates>, AttendanceError>;
    async fn list_attendance(
        &self,
        business_id: i64,
        params: &ListAttendanceParams,
    ) -> Result<(Vec<AttendanceRecord>, i64), AttendanceError>;
    async fn update_attendance_record(
        &self,
        business_id: i64,
        record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError>;
}

const PIN_MAX_FAILURES: i32 = 5;
const PIN_LOCKOUT_TTL: Duration = Duration::from_secs(15 * 60);
const QR_TOKEN_TTL: Duration = Duration::from_secs(5 * 60);

struct PinFailureState {
    count: i32,
    expires_at: Instant,
}

fn pin_failures() -> &'static Mutex<HashMap<String, PinFailureState>> {
    static FAILURES: OnceLock<Mutex<HashMap<String, PinFailureState>>> = OnceLock::new();
    FAILURES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn qr_tokens() -> &'static Mutex<HashMap<String, (String, Instant)>> {
    static TOKENS: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();
    TOKENS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct AttendanceService {
    repository: Arc<dyn AttendanceRepository>,
    tenant: Arc<dyn TenantResolver>,
    core: Option<Arc<CoreService>>,
}

impl AttendanceService {
    pub fn new(
        repository: Arc<dyn AttendanceRepository>,
        tenant: Arc<dyn TenantResolver>,
        core: Option<Arc<CoreService>>,
    ) -> Self {
        Self {
            repository,
            tenant,
            core,
        }
    }

    pub fn core(&self) -> Option<&Arc<CoreService>> {
        self.core.as_ref()
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn create_attendance_record(
        &self,
        business_id: i64,
        record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError> {
        self.repository
            .create_attendance_record(business_id, record)
            .await
    }

    pub async fn get_active_clock_in(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<Option<AttendanceRecord>, AttendanceError> {
        self.repository
            .get_active_clock_in(business_id, employee_id)
            .await
    }

    pub async fn get_attendance_config(
        &self,
        business_id: i64,
    ) -> Result<Option<AttendanceConfig>, AttendanceError> {
        self.repository.get_attendance_config(business_id).await
    }

    pub async fn clock_in(
        &self,
        business_id: i64,
        mut record: AttendanceRecord,
    ) -> Result<AttendanceRecord, AttendanceError> {
        if !is_valid_clock_in_method(&record.clock_in_method) {
            return Err(AttendanceError::InvalidClockInMethod);
        }
        let config = self.repository.get_attendance_config(business_id).await?;
        if let Some(config) = &config {
            validate_clock_in_method(config, &record.clock_in_method)?;
        }
        if self
            .repository
            .get_active_clock_in(business_id, record.employee_id)
            .await?
            .is_some()
        {
            return Err(AttendanceError::AlreadyClockedIn);
        }
        if let Some(config) = &config {
            if config.gps_enabled && record.clock_in_method == CLOCK_IN_METHOD_GPS {
                let mut reference_lat = config.default_location_lat;
                let mut reference_lng = config.default_location_lng;
                if record.location_id != 0 {
                    if let Some(location) = self
                        .repository
                        .get_location_coordinates(business_id, record.location_id)
                        .await?
                    {
                        if location.has_coords {
                            reference_lat = location.latitude;
                            reference_lng = location.longitude;
                        }
                    }
                }
                let distance = haversine_distance(
                    reference_lat,
                    reference_lng,
                    record.clock_in_lat,
                    record.clock_in_lng,
                );
                if distance > config.geofence_radius_m as f64 {
                    return Err(AttendanceError::GeofenceViolation);
                }
            }
        }
        let now = Utc::now().naive_utc();
        if record.clock_in_at.is_none() {
            record.clock_in_at = Some(now);
        }
        if record.date.is_empty() {
            record.date = record
                .clock_in_at
                .unwrap_or(now)
                .format("%Y-%m-%d")
                .to_string();
        }
        if record.status.is_empty() {
            record.status = "present".to_string();
        }
        self.repository
            .create_attendance_record(business_id, record)
            .await
    }

    pub async fn clock_out(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<AttendanceRecord, AttendanceError> {
        let mut active = match self
            .repository
            .get_active_clock_in(business_id, employee_id)
            .await?
        {
            Some(record) => record,
            None => return Err(AttendanceError::NotClockedIn),
        };
        let now = Utc::now().naive_utc();
        let clock_in_at = active.clock_in_at.unwrap_or(now);
        let duration = (now - clock_in_at).num_minutes() as i32;
        active.clock_out_at = Some(now);
        active.duration_minutes = duration;
        active.status = "present".to_string();
        self.repository
            .update_attendance_record(business_id, active)
            .await
    }

    pub async fn get_my_attendance(
        &self,
        business_id: i64,
        employee_id: i64,
        mut params: ListAttendanceParams,
    ) -> Result<(Vec<AttendanceRecord>, i64), AttendanceError> {
        if params.limit <= 0 {
            params.limit = 20;
        }
        if params.limit > 100 {
            params.limit = 100;
        }
        params.employee_id = employee_id;
        self.repository.list_attendance(business_id, &params).await
    }

    pub fn generate_qr_token(&self, business_id: i64, location_id: i64) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let key = qr_key(business_id, location_id);
        if let Ok(mut tokens) = qr_tokens().lock() {
            tokens.insert(key, (token.clone(), Instant::now() + QR_TOKEN_TTL));
        }
        token
    }

    pub fn validate_qr_token(
        &self,
        business_id: i64,
        location_id: i64,
        token: &str,
    ) -> Result<(), AttendanceError> {
        let key = qr_key(business_id, location_id);
        let entry = qr_tokens()
            .lock()
            .ok()
            .and_then(|mut tokens| tokens.remove(&key));
        match entry {
            Some((stored, expires_at)) if Instant::now() < expires_at && stored == token => Ok(()),
            _ => Err(AttendanceError::InvalidQrToken),
        }
    }

    pub async fn set_clock_in_pin(
        &self,
        business_id: i64,
        employee_id: i64,
        pin: &str,
    ) -> Result<(), AttendanceError> {
        let hash = bcrypt::hash_with_result(pin, 12)
            .map(|parts| parts.format_for_version(bcrypt::Version::TwoA))
            .map_err(|error| AttendanceError::Other(error.to_string()))?;
        self.repository
            .set_employee_pin_hash(business_id, employee_id, &hash)
            .await
    }

    pub fn is_pin_locked(&self, business_id: i64, employee_id: i64) -> bool {
        let key = pin_key(business_id, employee_id);
        let Ok(mut failures) = pin_failures().lock() else {
            return false;
        };
        match failures.get(&key) {
            Some(state) if Instant::now() < state.expires_at => state.count >= PIN_MAX_FAILURES,
            Some(_) => {
                failures.remove(&key);
                false
            }
            None => false,
        }
    }

    fn register_pin_failure(&self, business_id: i64, employee_id: i64) {
        let key = pin_key(business_id, employee_id);
        if let Ok(mut failures) = pin_failures().lock() {
            let now = Instant::now();
            let state = failures.entry(key).or_insert(PinFailureState {
                count: 0,
                expires_at: now,
            });
            if now >= state.expires_at {
                state.count = 0;
            }
            state.count += 1;
            state.expires_at = now + PIN_LOCKOUT_TTL;
        }
    }

    fn clear_pin_failures(&self, business_id: i64, employee_id: i64) {
        let key = pin_key(business_id, employee_id);
        if let Ok(mut failures) = pin_failures().lock() {
            failures.remove(&key);
        }
    }

    pub async fn validate_pin(
        &self,
        business_id: i64,
        employee_id: i64,
        pin: &str,
    ) -> Result<(), AttendanceError> {
        let hash = self
            .repository
            .get_employee_pin_hash(business_id, employee_id)
            .await?;
        let valid = bcrypt::verify(pin, &hash).unwrap_or(false);
        if !valid {
            self.register_pin_failure(business_id, employee_id);
            return Err(AttendanceError::InvalidPin);
        }
        self.clear_pin_failures(business_id, employee_id);
        Ok(())
    }
}

fn qr_key(business_id: i64, location_id: i64) -> String {
    format!("hr_attendance:{business_id}:qr:{location_id}")
}

fn pin_key(business_id: i64, employee_id: i64) -> String {
    format!("hr_attendance:pinfail:{business_id}:{employee_id}")
}

fn validate_clock_in_method(
    config: &AttendanceConfig,
    method: &str,
) -> Result<(), AttendanceError> {
    let enabled = match method {
        CLOCK_IN_METHOD_APP => config.app_enabled,
        CLOCK_IN_METHOD_QR => config.qr_enabled,
        CLOCK_IN_METHOD_GPS => config.gps_enabled,
        CLOCK_IN_METHOD_PIN => config.pin_enabled,
        CLOCK_IN_METHOD_FACIAL => config.facial_enabled,
        _ => return Err(AttendanceError::InvalidClockInMethod),
    };
    if !enabled {
        return Err(AttendanceError::ClockInMethodDisabled);
    }
    Ok(())
}

fn haversine_distance(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    let earth_radius_m = 6_371_000.0_f64;
    let d_lat = (lat2 - lat1) * std::f64::consts::PI / 180.0;
    let d_lng = (lng2 - lng1) * std::f64::consts::PI / 180.0;
    let a = (d_lat / 2.0).sin() * (d_lat / 2.0).sin()
        + (lat1 * std::f64::consts::PI / 180.0).cos()
            * (lat2 * std::f64::consts::PI / 180.0).cos()
            * (d_lng / 2.0).sin()
            * (d_lng / 2.0).sin();
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    earth_radius_m * c
}

#[allow(dead_code)]
fn _date_marker(_date: NaiveDate, _time: NaiveDateTime) {}

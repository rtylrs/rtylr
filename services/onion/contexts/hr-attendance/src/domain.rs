use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, Default)]
pub struct AttendanceRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub location_id: i64,
    pub date: String,
    pub clock_in_at: Option<NaiveDateTime>,
    pub clock_out_at: Option<NaiveDateTime>,
    pub duration_minutes: i32,
    pub clock_in_method: String,
    pub clock_in_lat: f64,
    pub clock_in_lng: f64,
    pub is_late: bool,
    pub late_minutes: i32,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AttendanceConfig {
    pub app_enabled: bool,
    pub qr_enabled: bool,
    pub gps_enabled: bool,
    pub pin_enabled: bool,
    pub facial_enabled: bool,
    pub geofence_radius_m: i32,
    pub default_location_lat: f64,
    pub default_location_lng: f64,
}

#[derive(Debug, Clone, Default)]
pub struct LocationCoordinates {
    pub latitude: f64,
    pub longitude: f64,
    pub has_coords: bool,
}

#[derive(Debug, Clone)]
pub struct ListAttendanceParams {
    pub employee_id: i64,
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttendanceError {
    AlreadyClockedIn,
    NotClockedIn,
    InvalidClockInMethod,
    ClockInMethodDisabled,
    GeofenceViolation,
    AttendanceNotFound,
    InvalidPin,
    PinNotSet,
    InvalidQrToken,
    Other(String),
}

impl std::fmt::Display for AttendanceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyClockedIn => formatter.write_str("employee is already clocked in"),
            Self::NotClockedIn => formatter.write_str("employee is not clocked in"),
            Self::InvalidClockInMethod => formatter.write_str("invalid clock-in method"),
            Self::ClockInMethodDisabled => {
                formatter.write_str("this clock-in method is not enabled")
            }
            Self::GeofenceViolation => {
                formatter.write_str("clock-in location is outside the allowed geofence")
            }
            Self::AttendanceNotFound => formatter.write_str("attendance record not found"),
            Self::InvalidPin => formatter.write_str("invalid clock-in PIN"),
            Self::PinNotSet => formatter.write_str("employee has not set a clock-in PIN"),
            Self::InvalidQrToken => formatter.write_str("invalid or expired QR token"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for AttendanceError {}

impl From<String> for AttendanceError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub const CLOCK_IN_METHOD_APP: &str = "app";
pub const CLOCK_IN_METHOD_GPS: &str = "gps";
pub const CLOCK_IN_METHOD_PIN: &str = "pin";
pub const CLOCK_IN_METHOD_QR: &str = "qr";
pub const CLOCK_IN_METHOD_FACIAL: &str = "facial";

pub fn is_valid_clock_in_method(method: &str) -> bool {
    matches!(
        method,
        CLOCK_IN_METHOD_APP
            | CLOCK_IN_METHOD_GPS
            | CLOCK_IN_METHOD_PIN
            | CLOCK_IN_METHOD_QR
            | CLOCK_IN_METHOD_FACIAL
    )
}

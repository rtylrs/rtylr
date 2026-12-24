use chrono::{Datelike, NaiveDate, NaiveDateTime};

pub const DEFAULT_SHIFT_COLOR: &str = "#4CAF50";
pub const DEFAULT_SHIFT_STATUS: &str = "scheduled";
pub const NO_DAY_OF_WEEK: i32 = -1;
pub const PERMISSION_MANAGE_SCHEDULES: &str = "manage_schedules";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShiftError {
    ShiftNotFound,
    RosterConflict,
    AvailabilityNotFound,
    AvailabilityKindAmbiguous,
    AvailabilityDayOutOfRange,
    AvailabilityDateInvalid,
    AvailabilityTimeInvalid,
    StaffNotLinked,
    PermissionDenied,
    BreakNotFound,
    BreakAlreadyOpen,
    BreakAlreadyEnded,
    InvalidBreakType,
    NotClockedIn,
    NoEmployeeProfile,
    InvalidScheduleDate,
    EmptyShiftName,
    EmptyShiftDate,
    EmptyShiftTime,
    Other(String),
}

impl From<String> for ShiftError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl ShiftError {
    pub fn message(&self) -> String {
        match self {
            Self::ShiftNotFound => "shift not found".to_string(),
            Self::RosterConflict => {
                "shift assignment conflicts with approved leave or another shift".to_string()
            }
            Self::AvailabilityNotFound => "availability entry not found".to_string(),
            Self::AvailabilityKindAmbiguous => {
                "exactly one of day_of_week and specific_date must be set".to_string()
            }
            Self::AvailabilityDayOutOfRange => {
                "day_of_week must be between 0 (Monday) and 6 (Sunday)".to_string()
            }
            Self::AvailabilityDateInvalid => {
                "specific_date must be a valid YYYY-MM-DD date".to_string()
            }
            Self::AvailabilityTimeInvalid => {
                "start_time and end_time must be HH:MM 24-hour times".to_string()
            }
            Self::StaffNotLinked => "employee has no linked staff record".to_string(),
            Self::PermissionDenied => "permission denied".to_string(),
            Self::BreakNotFound => "break not found".to_string(),
            Self::BreakAlreadyOpen => "break is already in progress".to_string(),
            Self::BreakAlreadyEnded => "break has already ended".to_string(),
            Self::InvalidBreakType => "break type must be Lunch, Short, or Other".to_string(),
            Self::NotClockedIn => "Clock in before starting a break".to_string(),
            Self::NoEmployeeProfile => {
                "Starting a break needs an employee profile in HR".to_string()
            }
            Self::InvalidScheduleDate => "week_start must be a valid YYYY-MM-DD date".to_string(),
            Self::EmptyShiftName => "shift name is required".to_string(),
            Self::EmptyShiftDate => "shift date is required for a staff shift".to_string(),
            Self::EmptyShiftTime => "shift start and end times are required".to_string(),
            Self::Other(message) => message.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ShiftRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub name: String,
    pub start_time: String,
    pub end_time: String,
    pub color: String,
    pub staff_id: i64,
    pub department_id: i64,
    pub date: String,
    pub break_duration_minutes: i32,
    pub status: String,
    pub clock_in_at: Option<NaiveDateTime>,
    pub clock_out_at: Option<NaiveDateTime>,
    pub hours_worked: f64,
    pub overtime_hours: f64,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl ShiftRecord {
    pub fn is_attendance(&self) -> bool {
        self.staff_id != 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct ShiftAssignmentRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    /// Holds the `hr_staff` id: the roster lists and assigns staff members.
    pub employee_id: i64,
    pub shift_id: i64,
    pub date: String,
    pub status: String,
    pub published: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ListShiftsParams {
    pub limit: i32,
    pub offset: i32,
    pub staff_id: i64,
    pub date: String,
    pub location_id: i64,
    pub kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct RosterParams {
    pub location_id: i64,
    pub week_start: String,
}

#[derive(Debug, Clone, Default)]
pub struct ConflictInfo {
    pub employee_id: i64,
    pub date: String,
    pub conflict_type: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct MyScheduleShift {
    pub id: i64,
    pub source: String,
    pub date: String,
    pub start_time: String,
    pub end_time: String,
    pub status: String,
    pub name: String,
    pub color: String,
    pub notes: String,
    pub published: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AvailabilityRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub day_of_week: i32,
    pub specific_date: String,
    pub start_time: String,
    pub end_time: String,
    pub is_available: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl AvailabilityRecord {
    pub fn is_exception(&self) -> bool {
        !self.specific_date.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ListAvailabilityParams {
    pub limit: i32,
    pub offset: i32,
    pub staff_id: i64,
    pub day_of_week: Option<i32>,
    pub date_from: String,
    pub date_to: String,
}

#[derive(Debug, Clone, Default)]
pub struct BreakRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub break_type: String,
    pub started_at: Option<NaiveDateTime>,
    pub ended_at: Option<NaiveDateTime>,
    pub duration_minutes: Option<i32>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StartBreakInput {
    pub employee_id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub break_type: String,
}

#[derive(Debug, Clone, Default)]
pub struct ListBreaksParams {
    pub employee_id: Option<i64>,
    pub limit: i32,
    pub offset: i32,
}

pub fn parse_date_strict(value: &str) -> Option<NaiveDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

pub fn is_valid_shift_time(value: &str) -> bool {
    let trimmed = value.trim();
    chrono::NaiveTime::parse_from_str(trimmed, "%H:%M").is_ok()
        || chrono::NaiveTime::parse_from_str(trimmed, "%H:%M:%S").is_ok()
}

pub fn is_valid_shift_status(value: &str) -> bool {
    matches!(
        value,
        "" | "scheduled" | "in_progress" | "completed" | "absent" | "cancelled"
    )
}

pub fn validate_shift(record: &ShiftRecord) -> Result<(), ShiftError> {
    if record.is_attendance() {
        if record.date.trim().is_empty() {
            return Err(ShiftError::EmptyShiftDate);
        }
    } else if record.name.trim().is_empty() {
        return Err(ShiftError::EmptyShiftName);
    }
    if record.start_time.trim().is_empty() || record.end_time.trim().is_empty() {
        return Err(ShiftError::EmptyShiftTime);
    }
    Ok(())
}

pub fn validate_availability(entry: &AvailabilityRecord) -> Result<(), ShiftError> {
    let has_day = entry.day_of_week != NO_DAY_OF_WEEK;
    let has_date = !entry.specific_date.is_empty();
    if has_day == has_date {
        return Err(ShiftError::AvailabilityKindAmbiguous);
    }
    if has_day && !(0..=6).contains(&entry.day_of_week) {
        return Err(ShiftError::AvailabilityDayOutOfRange);
    }
    if has_date && parse_date_strict(&entry.specific_date).is_none() {
        return Err(ShiftError::AvailabilityDateInvalid);
    }
    if !is_hour_minute(&entry.start_time) || !is_hour_minute(&entry.end_time) {
        return Err(ShiftError::AvailabilityTimeInvalid);
    }
    Ok(())
}

fn is_hour_minute(value: &str) -> bool {
    chrono::NaiveTime::parse_from_str(value, "%H:%M").is_ok()
        || chrono::NaiveTime::parse_from_str(value, "%H:%M:%S").is_ok()
}

pub fn normalize_break_type(raw: &str) -> Result<String, ShiftError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("Lunch".to_string());
    }
    match trimmed.to_lowercase().as_str() {
        "lunch" => Ok("Lunch".to_string()),
        "short" => Ok("Short".to_string()),
        "other" => Ok("Other".to_string()),
        _ => Err(ShiftError::InvalidBreakType),
    }
}

pub fn monday_first_weekday(date: NaiveDate) -> i32 {
    date.weekday().num_days_from_monday() as i32
}

pub fn trim_seconds(value: &str) -> String {
    if value.len() == 8 && value.as_bytes()[2] == b':' && value.as_bytes()[5] == b':' {
        value[..5].to_string()
    } else {
        value.to_string()
    }
}

pub fn trim_hhmm(value: &str) -> String {
    if value.len() >= 5 && value.as_bytes()[2] == b':' {
        value[..5].to_string()
    } else {
        value.to_string()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Segment {
    pub from: i32,
    pub to: i32,
}

fn minutes_of_day(value: &str) -> Option<i32> {
    for layout in ["%H:%M", "%H:%M:%S"] {
        if let Ok(time) = chrono::NaiveTime::parse_from_str(value, layout) {
            use chrono::Timelike;
            return Some((time.hour() * 60 + time.minute()) as i32);
        }
    }
    None
}

pub fn parse_window(start: &str, end: &str) -> Option<Vec<Segment>> {
    let s = minutes_of_day(start)?;
    let e = minutes_of_day(end)?;
    if s == e {
        return None;
    }
    if s < e {
        Some(vec![Segment { from: s, to: e }])
    } else {
        Some(vec![
            Segment {
                from: s,
                to: 24 * 60,
            },
            Segment { from: 0, to: e },
        ])
    }
}

pub fn windows_overlap(a: &[Segment], b: &[Segment]) -> bool {
    for x in a {
        for y in b {
            if x.from < y.to && y.from < x.to {
                return true;
            }
        }
    }
    false
}

pub fn window_contains(outer: &[Segment], inner: &[Segment]) -> bool {
    for i in inner {
        let mut covered = false;
        for o in outer {
            if o.from <= i.from && i.to <= o.to {
                covered = true;
                break;
            }
        }
        if !covered {
            return false;
        }
    }
    true
}

pub fn governing_entries(entries: &[AvailabilityRecord]) -> Vec<AvailabilityRecord> {
    let exceptions: Vec<AvailabilityRecord> = entries
        .iter()
        .filter(|entry| entry.is_exception())
        .cloned()
        .collect();
    if exceptions.is_empty() {
        entries.to_vec()
    } else {
        exceptions
    }
}

pub fn describe_conflict(conflict: &ConflictInfo) -> String {
    format!(
        "{} (employee {})",
        conflict.description, conflict.employee_id
    )
}

use chrono::NaiveDateTime;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Default)]
pub struct WorkScheduleRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub schedule_data: String,
    pub is_default: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScheduleShape {
    pub working_days: Vec<String>,
    pub start_time: String,
    pub end_time: String,
    pub break_minutes: i32,
    pub contracted_hours_per_week: f64,
    pub daily_ot_threshold_minutes: i32,
    pub weekly_ot_threshold_minutes: i32,
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Deserialize, Default)]
struct DecodedShape {
    #[serde(default, deserialize_with = "null_default")]
    working_days: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    start_time: String,
    #[serde(default, deserialize_with = "null_default")]
    end_time: String,
    #[serde(default, deserialize_with = "null_default")]
    break_minutes: i32,
    #[serde(default, deserialize_with = "null_default")]
    contracted_hours_per_week: f64,
    #[serde(default, deserialize_with = "null_default")]
    daily_ot_threshold_minutes: i32,
    #[serde(default, deserialize_with = "null_default")]
    weekly_ot_threshold_minutes: i32,
}

#[derive(Serialize)]
struct EncodedShape<'a> {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    working_days: &'a Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    start_time: &'a String,
    #[serde(skip_serializing_if = "String::is_empty")]
    end_time: &'a String,
    #[serde(skip_serializing_if = "is_zero_i32")]
    break_minutes: i32,
    #[serde(skip_serializing_if = "is_zero_f64")]
    contracted_hours_per_week: f64,
    #[serde(skip_serializing_if = "is_zero_i32")]
    daily_ot_threshold_minutes: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    weekly_ot_threshold_minutes: i32,
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

pub fn decode_schedule_shape(raw: &str) -> ScheduleShape {
    if raw.trim().is_empty() {
        return ScheduleShape::default();
    }
    let decoded: DecodedShape = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(_) => return ScheduleShape::default(),
    };
    ScheduleShape {
        working_days: decoded.working_days,
        start_time: decoded.start_time,
        end_time: decoded.end_time,
        break_minutes: decoded.break_minutes,
        contracted_hours_per_week: decoded.contracted_hours_per_week,
        daily_ot_threshold_minutes: decoded.daily_ot_threshold_minutes,
        weekly_ot_threshold_minutes: decoded.weekly_ot_threshold_minutes,
    }
}

pub fn encode_schedule_shape(shape: &ScheduleShape) -> Result<String, String> {
    serde_json::to_string(&EncodedShape {
        working_days: &shape.working_days,
        start_time: &shape.start_time,
        end_time: &shape.end_time,
        break_minutes: shape.break_minutes,
        contracted_hours_per_week: shape.contracted_hours_per_week,
        daily_ot_threshold_minutes: shape.daily_ot_threshold_minutes,
        weekly_ot_threshold_minutes: shape.weekly_ot_threshold_minutes,
    })
    .map_err(|error| error.to_string())
}

pub fn defaulted_schedule_data(raw: &str) -> String {
    if raw.trim().is_empty() {
        "{}".to_string()
    } else {
        raw.to_string()
    }
}

//! Shifts, the weekly schedule, the roster and the caller's own schedule.
//! `/hr/shifts` takes `kind`/`staff_id` and a DELETE body that the compat
//! contract does not declare, and `/hr/shifts/my-schedule` has no contract,
//! so those go through the REST helpers; everything else uses the generated
//! compatibility client.

use crate::json;
use rtylr_api::contracts::hr::compat::v1::{
    CompatibilityServiceClient, GetRosterQuery, GetShiftsQuery,
};
use rtylr_api::contracts::hr::staff::v1::{ListStaffQuery, StaffServiceClient};
use rtylr_api::{ApiError, Client};
use serde_json::{json as j, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const SHIFT_STATUSES: [&str; 5] = [
    "scheduled",
    "in_progress",
    "completed",
    "absent",
    "cancelled",
];

/// One attendance shift row (`GET /hr/shifts?kind=attendance`).
#[derive(Debug, Clone, PartialEq)]
pub struct DayShift {
    pub id: i64,
    pub staff_id: i64,
    pub date: String,
    pub start_time: String,
    pub end_time: String,
    pub color: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShiftPage {
    pub shifts: Vec<DayShift>,
    pub total: i64,
    pub offset: i64,
}

fn positive_id(v: &Value, key: &str) -> Result<i64, String> {
    let id = json::i64(v, key);
    if id > 0 {
        Ok(id)
    } else {
        Err(format!("shift {key} is missing"))
    }
}

/// Mirrors the web's zod `attendancePage`: ids must be positive and the
/// status falls back to `scheduled`; anything malformed fails the load rather
/// than silently dropping rows.
pub fn parse_shift_page(v: &Value) -> Result<ShiftPage, String> {
    let rows = match json::get(v, "shifts") {
        Some(Value::Array(a)) => a.as_slice(),
        None => &[],
        Some(_) => return Err("shifts is not a list".into()),
    };
    let mut shifts = Vec::with_capacity(rows.len());
    for r in rows {
        let status = json::str(r, "status");
        shifts.push(DayShift {
            id: positive_id(r, "id")?,
            staff_id: positive_id(r, "staff_id")?,
            date: json::str(r, "date"),
            start_time: json::str(r, "start_time"),
            end_time: json::str(r, "end_time"),
            color: json::str(r, "color"),
            status: if SHIFT_STATUSES.contains(&status.as_str()) {
                status
            } else {
                "scheduled".into()
            },
        });
    }
    let total = json::i64(v, "total");
    let offset = json::i64(v, "offset");
    if total < 0 || offset < 0 {
        return Err("invalid shift page bounds".into());
    }
    Ok(ShiftPage {
        shifts,
        total,
        offset,
    })
}

/// Every attendance shift on `day`, following the server's pages. A page that
/// does not continue where the last one stopped is an error, as on the web.
pub fn list_day_shifts(c: &Client, day: &str) -> Result<Vec<DayShift>, ApiError> {
    let mut rows: Vec<DayShift> = Vec::new();
    loop {
        let q = vec![
            ("date", day.to_string()),
            ("kind", "attendance".to_string()),
            ("offset", rows.len().to_string()),
        ];
        let v = super::get(c, "/hr/shifts", &q)?;
        let page =
            parse_shift_page(&v).map_err(|e| ApiError::Decode(format!("/hr/shifts: {e}")))?;
        let before = rows.len() as i64;
        if page.offset != before || (page.shifts.is_empty() && before < page.total) {
            return Err(ApiError::Decode("/hr/shifts: incomplete shift page".into()));
        }
        rows.extend(page.shifts);
        if rows.len() as i64 >= page.total {
            return Ok(rows);
        }
    }
}

/// Shifts for every listed day, in order.
pub fn list_shifts_for_days(c: &Client, days: &[String]) -> Result<Vec<DayShift>, ApiError> {
    let mut out = Vec::new();
    for d in days {
        out.extend(list_day_shifts(c, d)?);
    }
    Ok(out)
}

/// A staff member as the schedule screens show them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StaffRef {
    pub id: i64,
    pub name: String,
    pub role: String,
}

pub fn list_staff(c: &Client) -> Result<Vec<StaffRef>, ApiError> {
    let q = ListStaffQuery {
        search: Some(String::new()),
        department_id: Some(String::new()),
        status: Some(String::new()),
    };
    let res = StaffServiceClient(c).list_staff(&q)?;
    Ok(res
        .staff
        .into_iter()
        .map(|s| {
            let full = format!("{} {}", s.first_name, s.last_name)
                .trim()
                .to_string();
            StaffRef {
                id: s.id.get(),
                name: if full.is_empty() { s.email } else { full },
                role: s.role,
            }
        })
        .collect())
}

/// A shift template (`GET /hr/shifts` without filters).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShiftTemplate {
    pub id: i64,
    pub name: String,
    pub start_time: String,
    pub end_time: String,
    pub color: String,
}

pub fn list_templates(c: &Client) -> Result<Vec<ShiftTemplate>, ApiError> {
    let v = CompatibilityServiceClient(c).get_shifts(&GetShiftsQuery::default())?;
    Ok(json::list(&v, &["shifts"])
        .iter()
        .map(|s| ShiftTemplate {
            id: json::i64(s, "id"),
            name: json::str(s, "name"),
            start_time: json::str(s, "start_time"),
            end_time: json::str(s, "end_time"),
            color: json::str(s, "color"),
        })
        .collect())
}

pub fn create_schedule_shift(
    c: &Client,
    staff_id: i64,
    date: &str,
    start: &str,
    end: &str,
) -> Result<Value, ApiError> {
    CompatibilityServiceClient(c).upsert_shift(
        &j!({ "staff_id": staff_id, "date": date, "start_time": start, "end_time": end }),
    )
}

pub fn delete_schedule_shift(c: &Client, id: i64) -> Result<Value, ApiError> {
    super::delete(c, "/hr/shifts", Some(j!({ "id": id })))
}

pub fn publish_week(c: &Client, week_start: &str) -> Result<Value, ApiError> {
    CompatibilityServiceClient(c).publish_roster(&j!({ "week_start": week_start }))
}

// ---- Roster ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct RosterAssignment {
    pub id: i64,
    pub shift_id: i64,
    pub shift_name: String,
    pub date: String,
    pub start_time: String,
    pub end_time: String,
    pub color: String,
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RosterEntry {
    pub staff_id: i64,
    pub staff_name: String,
    pub assignments: Vec<RosterAssignment>,
}

#[derive(Debug, Clone, Default)]
pub struct Roster {
    pub entries: Vec<RosterEntry>,
    pub templates: Vec<ShiftTemplate>,
}

impl Roster {
    pub fn has_conflicts(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.assignments.iter().any(|a| a.conflict))
    }
}

/// Joins roster assignments with templates and staff, marking conflicts the
/// way the web's `useGetRoster` does: a conflict without an employee and date
/// flags every assignment.
pub fn build_roster(
    raw: &Value,
    templates: &[ShiftTemplate],
    staff: &[StaffRef],
) -> Vec<RosterEntry> {
    let mut keys: HashSet<(i64, String)> = HashSet::new();
    let mut unscoped = false;
    for c in json::array(raw, "conflicts") {
        if !c.is_object() {
            unscoped = true;
            continue;
        }
        let id = json::i64(c, "employee_id");
        let date = json::str(c, "date");
        if id == 0 || date.is_empty() {
            unscoped = true;
        } else {
            keys.insert((id, date));
        }
    }
    let by_template: HashMap<i64, &ShiftTemplate> = templates.iter().map(|t| (t.id, t)).collect();
    let assignments = json::array(raw, "assignments");
    let mut ids: Vec<i64> = staff.iter().map(|s| s.id).collect();
    let mut seen: BTreeSet<i64> = ids.iter().copied().collect();
    for a in assignments {
        let id = json::i64(a, "employee_id");
        if seen.insert(id) {
            ids.push(id);
        }
    }
    ids.into_iter()
        .map(|staff_id| {
            let staff_name = staff
                .iter()
                .find(|s| s.id == staff_id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| format!("#{staff_id}"));
            let assignments = assignments
                .iter()
                .filter(|a| json::i64(a, "employee_id") == staff_id)
                .map(|a| {
                    let shift_id = json::i64(a, "shift_id");
                    let date = json::str(a, "date");
                    let t = by_template.get(&shift_id);
                    RosterAssignment {
                        id: json::i64(a, "id"),
                        shift_id,
                        shift_name: t.map(|t| t.name.clone()).unwrap_or_default(),
                        start_time: t.map(|t| t.start_time.clone()).unwrap_or_default(),
                        end_time: t.map(|t| t.end_time.clone()).unwrap_or_default(),
                        color: t.map(|t| t.color.clone()).unwrap_or_default(),
                        conflict: unscoped || keys.contains(&(staff_id, date.clone())),
                        date,
                    }
                })
                .collect();
            RosterEntry {
                staff_id,
                staff_name,
                assignments,
            }
        })
        .collect()
}

pub fn get_roster(c: &Client, week_start: &str) -> Result<Roster, ApiError> {
    let q = GetRosterQuery {
        week_start: Some(week_start.to_string()),
        ..Default::default()
    };
    let raw = CompatibilityServiceClient(c).get_roster(&q)?;
    let templates = list_templates(c)?;
    let staff = list_staff(c)?;
    Ok(Roster {
        entries: build_roster(&raw, &templates, &staff),
        templates,
    })
}

/// Creates an assignment; returns the server's advisory warnings (e.g. an
/// assignee's stated availability), which are shown as given.
pub fn create_assignment(
    c: &Client,
    staff_id: i64,
    shift_id: i64,
    date: &str,
) -> Result<Vec<String>, ApiError> {
    let v = CompatibilityServiceClient(c).create_shift_assignment(
        &j!({ "employee_id": staff_id, "shift_id": shift_id, "date": date }),
    )?;
    Ok(json::strings(&v, "warnings"))
}

// ---- My schedule -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct MyShift {
    pub id: i64,
    pub source: String,
    pub date: String,
    pub start_time: String,
    pub end_time: String,
    pub status: String,
    pub name: String,
}

pub fn my_schedule(c: &Client, week_start: &str) -> Result<Vec<MyShift>, ApiError> {
    let v = super::get(
        c,
        "/hr/shifts/my-schedule",
        &[("week_start", week_start.to_string())],
    )?;
    Ok(json::list(&v, &["shifts"])
        .iter()
        .map(|s| MyShift {
            id: json::i64(s, "id"),
            source: json::str(s, "source"),
            date: json::str(s, "date"),
            start_time: json::str(s, "start_time"),
            end_time: json::str(s, "end_time"),
            status: json::str(s, "status"),
            name: json::str(s, "name"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{build_roster, parse_shift_page, ShiftTemplate, StaffRef};
    use serde_json::json;

    #[test]
    fn shift_pages_validate_ids_and_default_status() {
        let ok = parse_shift_page(&json!({
            "shifts": [{"id": "4", "staff_id": 2, "date": "2026-12-07", "start_time": "09:00", "end_time": "17:00", "status": "weird"}],
            "total": 1, "offset": 0
        }))
        .unwrap();
        assert_eq!(ok.shifts[0].id, 4);
        assert_eq!(ok.shifts[0].status, "scheduled");
        assert!(parse_shift_page(
            &json!({"shifts": [{"id": 0, "staff_id": 2}], "total": 1, "offset": 0})
        )
        .is_err());
        assert!(
            parse_shift_page(&json!({"shifts": [{"id": 1}], "total": 1, "offset": 0})).is_err()
        );
        assert_eq!(
            parse_shift_page(&json!({"total": 0, "offset": 0}))
                .unwrap()
                .shifts
                .len(),
            0
        );
    }

    #[test]
    fn roster_joins_templates_and_scopes_conflicts() {
        let templates = vec![ShiftTemplate {
            id: 9,
            name: "Early".into(),
            start_time: "06:00".into(),
            end_time: "14:00".into(),
            color: String::new(),
        }];
        let staff = vec![
            StaffRef {
                id: 1,
                name: "Rana".into(),
                role: String::new(),
            },
            StaffRef {
                id: 2,
                name: "Omar".into(),
                role: String::new(),
            },
        ];
        let raw = json!({
            "assignments": [
                {"id": 10, "employee_id": "1", "shift_id": 9, "date": "2026-12-07"},
                {"id": 11, "employee_id": 3, "shift_id": 9, "date": "2026-12-08"}
            ],
            "conflicts": [{"employee_id": 1, "date": "2026-12-07"}]
        });
        let r = build_roster(&raw, &templates, &staff);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].assignments[0].start_time, "06:00");
        assert!(r[0].assignments[0].conflict);
        assert!(r[1].assignments.is_empty());
        assert_eq!(r[2].staff_name, "#3");
        assert!(!r[2].assignments[0].conflict);

        let unscoped = build_roster(
            &json!({"assignments": [{"id": 1, "employee_id": 2, "shift_id": 9, "date": "x"}], "conflicts": ["clash"]}),
            &templates,
            &staff,
        );
        assert!(unscoped[1].assignments[0].conflict);
    }
}

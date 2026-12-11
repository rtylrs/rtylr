//! Reviews, 1-on-1s, review cycles, goals and the self-review. Generated
//! clients where a contract exists; the legacy `/hr/performance/*` routes go
//! through the untyped compatibility contract and are parsed here.

use crate::json;
use rtylr_api::contracts::hr::compat::v1::{
    CompatibilityServiceClient, GetPerformanceReviewsQuery,
};
use rtylr_api::contracts::hr::one_on_one::v1::{CreateOneOnOneRequest, OneOnOneServiceClient};
use rtylr_api::contracts::hr::performance::v1::{
    CreateReviewCycleRequest, ListGoalsQuery, OpenReviewCycleRequest, PerformanceServiceClient,
    SubmitReviewRequest,
};
use rtylr_api::contracts::hr::review::v1::{CreateReviewRequest, ReviewServiceClient};
use rtylr_api::contracts::hr::staff::v1::{ListStaffQuery, StaffServiceClient};
use rtylr_api::{ApiError, Client};
use serde_json::{json, Value};
use std::collections::HashMap;

/// A staff member for pickers: id and display name.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: i64,
    pub name: String,
}

pub fn staff(c: &Client) -> Result<Vec<Person>, ApiError> {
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
            Person {
                id: s.id.get(),
                name: if full.is_empty() { s.email } else { full },
            }
        })
        .collect())
}

pub fn names(people: &[Person]) -> HashMap<i64, String> {
    people.iter().map(|p| (p.id, p.name.clone())).collect()
}

/// `hr_employees.id` of the signed-in user (`/hr/employees/me`), which is not
/// the hub user id.
pub fn my_employee_id(c: &Client) -> Result<i64, ApiError> {
    let v = CompatibilityServiceClient(c).get_my_employee()?;
    let id = json::get(&v, "employee")
        .map(|e| json::i64(e, "id"))
        .unwrap_or(0);
    if id > 0 {
        Ok(id)
    } else {
        Err(ApiError::NotFound(None))
    }
}

// ---- Reviews (hr.review.v1) ---------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub id: i64,
    pub staff: String,
    pub reviewer: String,
    pub period: String,
    /// `draft` | `submitted` | `completed`, the web's display mapping.
    pub status: &'static str,
    pub overall: f64,
    pub goals: f64,
    pub values: f64,
    pub skills: f64,
    pub notes: String,
}

pub fn review_status(api: &str) -> &'static str {
    match api.to_ascii_lowercase().as_str() {
        "submitted" => "submitted",
        "acknowledged" => "completed",
        _ => "draft",
    }
}

pub fn list_reviews(c: &Client) -> Result<Vec<Review>, ApiError> {
    let res = ReviewServiceClient(c).list_reviews()?;
    let names = names(&staff(c)?);
    let name = |id: i64| names.get(&id).cloned().unwrap_or_default();
    Ok(res
        .reviews
        .into_iter()
        .map(|r| Review {
            id: r.id.get(),
            staff: name(r.staff_id.get()),
            reviewer: name(r.reviewer_id.get()),
            period: r.period,
            status: review_status(&r.status),
            overall: r.rating,
            goals: r.goals_rating,
            values: r.values_rating,
            skills: r.skills_rating,
            notes: r.notes,
        })
        .collect())
}

/// The overall score the web derives: the rounded mean of the three ratings.
pub fn overall_rating(goals: u8, values: u8, skills: u8) -> u8 {
    ((goals as f64 + values as f64 + skills as f64) / 3.0).round() as u8
}

pub struct NewReview {
    pub staff_id: i64,
    pub reviewer_id: i64,
    pub period: String,
    pub goals: u8,
    pub values: u8,
    pub skills: u8,
    pub notes: String,
}

pub fn create_review(c: &Client, r: &NewReview) -> Result<(), ApiError> {
    ReviewServiceClient(c).create_review(&CreateReviewRequest {
        staff_id: r.staff_id.into(),
        reviewer_id: r.reviewer_id.into(),
        period: r.period.clone(),
        rating: overall_rating(r.goals, r.values, r.skills) as f64,
        goals_rating: r.goals as f64,
        values_rating: r.values as f64,
        skills_rating: r.skills as f64,
        notes: r.notes.clone(),
        status: "submitted".into(),
    })?;
    Ok(())
}

// ---- 1-on-1s (hr.one_on_one.v1) -------------------------------------------------

pub const ONE_ON_ONE_MINUTES: i64 = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct OneOnOne {
    pub id: i64,
    pub manager: String,
    pub report: String,
    pub scheduled_at: String,
    /// `scheduled` | `completed` | `cancelled`.
    pub status: &'static str,
    pub topics: Vec<String>,
    pub notes: String,
}

pub fn one_on_one_status(api: &str) -> &'static str {
    match api.to_ascii_lowercase().as_str() {
        "completed" => "completed",
        "cancelled" => "cancelled",
        _ => "scheduled",
    }
}

/// Topics travel as a JSON array in `action_items`; older rows hold lines.
pub fn topics_from_action_items(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return vec![];
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
            .collect(),
        Ok(_) => vec![],
        Err(_) => raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
    }
}

/// "a, b ,, c" → `["a","b","c"]`.
pub fn split_topics(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn list_one_on_ones(c: &Client) -> Result<Vec<OneOnOne>, ApiError> {
    let res = OneOnOneServiceClient(c).list_one_on_ones()?;
    let names = names(&staff(c)?);
    let name = |id: i64| names.get(&id).cloned().unwrap_or_default();
    Ok(res
        .one_on_ones
        .into_iter()
        .map(|o| OneOnOne {
            id: o.id.get(),
            manager: name(o.manager_id.get()),
            report: name(o.staff_id.get()),
            scheduled_at: o.scheduled_at,
            status: one_on_one_status(&o.status),
            topics: topics_from_action_items(&o.action_items),
            notes: o.notes,
        })
        .collect())
}

pub fn create_one_on_one(
    c: &Client,
    manager_id: i64,
    report_id: i64,
    scheduled_at: String,
    topics: &[String],
) -> Result<(), ApiError> {
    OneOnOneServiceClient(c).create_one_on_one(&CreateOneOnOneRequest {
        manager_id: manager_id.into(),
        staff_id: report_id.into(),
        scheduled_at,
        notes: String::new(),
        action_items: serde_json::to_string(topics).unwrap_or_else(|_| "[]".into()),
        status: "scheduled".into(),
    })?;
    Ok(())
}

// ---- Review cycles, reviews and goals (hr.performance.v1 + compat) ---------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cycle {
    pub id: i64,
    pub name: String,
    pub period_start: String,
    pub period_end: String,
    pub status: String,
}

pub fn list_cycles(c: &Client) -> Result<Vec<Cycle>, ApiError> {
    let res = PerformanceServiceClient(c).list_review_cycles()?;
    Ok(res
        .cycles
        .into_iter()
        .map(|x| Cycle {
            id: x.id.get(),
            name: x.name,
            period_start: x.period_start,
            period_end: x.period_end,
            status: x.status,
        })
        .collect())
}

pub fn create_cycle(
    c: &Client,
    name: String,
    period_start: String,
    period_end: String,
) -> Result<(), ApiError> {
    PerformanceServiceClient(c).create_review_cycle(&CreateReviewCycleRequest {
        name,
        period_start,
        period_end,
        ..Default::default()
    })?;
    Ok(())
}

pub fn open_cycle(c: &Client, id: i64) -> Result<(), ApiError> {
    PerformanceServiceClient(c).open_review_cycle(&OpenReviewCycleRequest {
        cycle_id: id.into(),
    })?;
    Ok(())
}

pub fn get_cycle(c: &Client, id: i64) -> Result<Cycle, ApiError> {
    let v = CompatibilityServiceClient(c).get_review_cycle(id)?;
    let x = json::get(&v, "cycle").unwrap_or(&v);
    Ok(Cycle {
        id: json::i64(x, "id"),
        name: json::str(x, "name"),
        period_start: json::str(x, "period_start"),
        period_end: json::str(x, "period_end"),
        status: json::str(x, "status"),
    })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PerfReview {
    pub id: i64,
    pub employee_id: i64,
    pub reviewer_employee_id: i64,
    pub review_cycle_id: i64,
    pub review_type: String,
    pub status: String,
    pub overall_rating: String,
    pub narrative: String,
    pub shared: bool,
}

impl PerfReview {
    fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            employee_id: json::i64(v, "employee_id"),
            reviewer_employee_id: json::i64(v, "reviewer_employee_id"),
            review_cycle_id: json::i64(v, "review_cycle_id"),
            review_type: json::str(v, "review_type"),
            status: json::str(v, "status"),
            overall_rating: json::str(v, "overall_rating"),
            narrative: json::str(v, "narrative"),
            shared: json::i64(v, "shared_with_employee_at") > 0,
        }
    }

    /// Only a submitted review that has not been shared yet can be shared.
    pub fn can_share(&self) -> bool {
        self.status == "submitted" && !self.shared
    }

    pub fn is_submitted(&self) -> bool {
        matches!(self.status.as_str(), "submitted" | "completed" | "shared")
    }
}

/// The server has no status filter, so `status` narrows the returned page
/// client-side, as the web does.
pub fn list_perf_reviews(
    c: &Client,
    cycle_id: Option<i64>,
    status: Option<&str>,
) -> Result<Vec<PerfReview>, ApiError> {
    let q = GetPerformanceReviewsQuery {
        cycle_id: cycle_id.map(|i| i.to_string()),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_performance_reviews(&q)?;
    let all = json::list(&v, &["reviews"])
        .iter()
        .map(PerfReview::from_json);
    Ok(match status.filter(|s| !s.is_empty()) {
        Some(s) => all.filter(|r| r.status.eq_ignore_ascii_case(s)).collect(),
        None => all.collect(),
    })
}

pub fn share_review(c: &Client, id: i64) -> Result<(), ApiError> {
    CompatibilityServiceClient(c).share_performance_review(id, &json!({ "id": id }))?;
    Ok(())
}

pub fn submit_review(
    c: &Client,
    review_id: i64,
    overall_rating: String,
    narrative: String,
) -> Result<(), ApiError> {
    PerformanceServiceClient(c).submit_review(&SubmitReviewRequest {
        review_id: review_id.into(),
        overall_rating,
        narrative,
    })?;
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Goal {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub status: String,
    pub weight: Option<f64>,
}

pub fn list_goals(
    c: &Client,
    employee_id: Option<i64>,
    cycle_id: Option<i64>,
) -> Result<Vec<Goal>, ApiError> {
    let q = ListGoalsQuery {
        employee_id: employee_id.filter(|i| *i > 0).map(Into::into),
        review_cycle_id: cycle_id.filter(|i| *i > 0).map(Into::into),
    };
    let res = PerformanceServiceClient(c).list_goals(&q)?;
    Ok(res
        .goals
        .into_iter()
        .map(|g| Goal {
            id: g.id.get(),
            title: g.title,
            description: g.description,
            status: g.status,
            weight: g.weight,
        })
        .collect())
}

pub fn create_goal(
    c: &Client,
    employee_id: i64,
    cycle_id: i64,
    title: String,
    description: String,
    weight: Option<f64>,
) -> Result<(), ApiError> {
    CompatibilityServiceClient(c).create_goal(&json!({
        "employee_id": employee_id,
        "review_cycle_id": cycle_id,
        "title": title,
        "description": description,
        "weight": weight.unwrap_or(0.0),
    }))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        one_on_one_status, overall_rating, review_status, split_topics, topics_from_action_items,
        PerfReview,
    };
    use serde_json::json;

    #[test]
    fn overall_is_the_rounded_mean() {
        assert_eq!(overall_rating(4, 4, 4), 4);
        assert_eq!(overall_rating(5, 4, 4), 4);
        assert_eq!(overall_rating(5, 5, 4), 5);
        assert_eq!(overall_rating(1, 1, 2), 1);
    }

    #[test]
    fn statuses_map_like_the_web() {
        assert_eq!(review_status("ACKNOWLEDGED"), "completed");
        assert_eq!(review_status("submitted"), "submitted");
        assert_eq!(review_status("whatever"), "draft");
        assert_eq!(one_on_one_status("cancelled"), "cancelled");
        assert_eq!(one_on_one_status(""), "scheduled");
    }

    #[test]
    fn topics_round_trip_and_fall_back_to_lines() {
        assert_eq!(
            split_topics(" Career, ,Blockers ,"),
            vec!["Career", "Blockers"]
        );
        assert_eq!(
            topics_from_action_items(r#"["a",""," b"]"#),
            vec!["a", " b"]
        );
        assert_eq!(topics_from_action_items("one\n\n two "), vec!["one", "two"]);
        assert!(topics_from_action_items("").is_empty());
    }

    #[test]
    fn share_needs_an_unshared_submitted_review() {
        let r = PerfReview::from_json(&json!({"id": "3", "status": "submitted"}));
        assert!(r.can_share());
        let shared =
            PerfReview::from_json(&json!({"status": "submitted", "shared_with_employee_at": "17"}));
        assert!(!shared.can_share());
        assert!(shared.is_submitted());
        assert!(!PerfReview::from_json(&json!({"status": "draft"})).is_submitted());
    }
}

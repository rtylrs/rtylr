//! Recruit admin endpoints. None of the web's admin paths have a generated
//! contract (`recruit.career.v1` serves different paths), so they go
//! through the REST fallback, as on the web (`createRestRouteClient`).

use super::{delete, get, post, put};
use crate::json;
use rtylr_api::{ApiError, Client};
use serde_json::{json, Value};

pub const PUBLIC_URL: &str = "https://recruit.rtylr.com";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Career {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub requirements: String,
    pub salary_min: f64,
    pub salary_max: f64,
    pub salary_currency: String,
    pub is_published: bool,
}

impl Career {
    fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            slug: json::str(v, "slug"),
            title: json::str(v, "title"),
            department: json::str(v, "department"),
            location: json::str(v, "location"),
            employment_type: json::str(v, "employment_type"),
            work_mode: json::str(v, "work_mode"),
            seniority: json::str(v, "seniority"),
            details: json::str(v, "details"),
            requirements: json::str(v, "requirements"),
            salary_min: json::f64(v, "salary_min"),
            salary_max: json::f64(v, "salary_max"),
            salary_currency: json::str(v, "salary_currency"),
            is_published: json::bool(v, "is_published"),
        }
    }
}

/// Body for create (no id) and update (with id).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CareerBody {
    pub id: Option<i64>,
    pub slug: String,
    pub title: String,
    pub department: String,
    pub location: String,
    pub employment_type: String,
    pub work_mode: String,
    pub seniority: String,
    pub details: String,
    pub requirements: String,
    pub salary_min: Option<f64>,
    pub salary_max: Option<f64>,
    pub salary_currency: String,
    pub is_published: bool,
}

impl CareerBody {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "slug": self.slug,
            "title": self.title,
            "department": self.department,
            "location": self.location,
            "employment_type": self.employment_type,
            "work_mode": self.work_mode,
            "seniority": self.seniority,
            "details": self.details,
            "requirements": self.requirements,
            "salary_currency": self.salary_currency,
            "is_published": self.is_published,
        });
        if let Some(id) = self.id {
            v["id"] = json!(id);
        }
        if let Some(n) = self.salary_min {
            v["salary_min"] = json!(n);
        }
        if let Some(n) = self.salary_max {
            v["salary_max"] = json!(n);
        }
        v
    }
}

pub fn careers(c: &Client) -> Result<Vec<Career>, ApiError> {
    let v = get(c, "/recruit/careers", &[])?;
    Ok(json::list(&v, &["careers"])
        .iter()
        .map(Career::from_json)
        .collect())
}

pub fn save_career(c: &Client, body: &CareerBody) -> Result<(), ApiError> {
    if body.id.is_some() {
        put(c, "/recruit/careers", body.to_json())?;
    } else {
        post(c, "/recruit/careers", body.to_json())?;
    }
    Ok(())
}

pub fn delete_career(c: &Client, id: i64) -> Result<(), ApiError> {
    delete(c, "/recruit/careers", Some(json!({ "id": id }))).map(|_| ())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Submission {
    pub id: i64,
    pub career_id: i64,
    pub candidate_name: String,
    pub email: String,
    pub phone: String,
    pub has_resume: bool,
    pub cover_letter: String,
    pub status: String,
    pub answers_json: String,
    pub career_title: String,
    pub created_at: String,
}

impl Submission {
    fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            career_id: json::i64(v, "career_id"),
            candidate_name: json::str(v, "candidate_name"),
            email: json::str(v, "email"),
            phone: json::str(v, "phone"),
            has_resume: !json::str(v, "resume_url").is_empty(),
            cover_letter: json::str(v, "cover_letter"),
            status: json::str(v, "status"),
            answers_json: json::str(v, "answers_json"),
            career_title: json::str(v, "career_title"),
            created_at: json::str(v, "created_at"),
        }
    }
}

pub fn submissions(
    c: &Client,
    status: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Submission>, ApiError> {
    let mut q: Vec<(&'static str, String)> =
        vec![("limit", limit.to_string()), ("offset", offset.to_string())];
    if let Some(s) = status {
        q.insert(0, ("status", s.to_string()));
    }
    let v = get(c, "/recruit/submissions", &q)?;
    Ok(json::list(&v, &["submissions"])
        .iter()
        .map(Submission::from_json)
        .collect())
}

pub fn set_submission_status(c: &Client, id: i64, status: &str) -> Result<(), ApiError> {
    put(
        c,
        "/recruit/submissions/status",
        json!({ "id": id, "status": status }),
    )
    .map(|_| ())
}

/// A signed, short-lived resume link; only http(s) is accepted.
pub fn resume_url(c: &Client, submission_id: i64) -> Result<String, ApiError> {
    let v = get(
        c,
        "/recruit/submissions/resume-url",
        &[("submission_id", submission_id.to_string())],
    )?;
    let url = json::str(&v, "url");
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(url)
    } else {
        Err(ApiError::Decode("resume-url: unsupported scheme".into()))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormField {
    pub id: i64,
    pub career_id: i64,
    pub kind: String,
    pub label: String,
    pub placeholder: String,
    pub required: bool,
    pub options_json: String,
    pub position: i64,
}

impl FormField {
    fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            career_id: json::i64(v, "career_id"),
            kind: json::str(v, "kind"),
            label: json::str(v, "label"),
            placeholder: json::str(v, "placeholder"),
            required: json::bool(v, "required"),
            options_json: json::str(v, "options_json"),
            position: json::i64(v, "position"),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "career_id": self.career_id,
            "kind": self.kind,
            "label": self.label,
            "placeholder": self.placeholder,
            "required": self.required,
            "options_json": self.options_json,
            "position": self.position,
        });
        if self.id > 0 {
            v["id"] = json!(self.id);
        }
        v
    }
}

pub fn form_fields(c: &Client, career_id: i64) -> Result<Vec<FormField>, ApiError> {
    let v = get(
        c,
        "/recruit/form-fields",
        &[("career_id", career_id.to_string())],
    )?;
    Ok(json::list(&v, &["fields"])
        .iter()
        .map(FormField::from_json)
        .collect())
}

pub fn create_form_field(c: &Client, f: &FormField) -> Result<(), ApiError> {
    post(c, "/recruit/form-fields", f.to_json()).map(|_| ())
}

pub fn update_form_field(c: &Client, f: &FormField) -> Result<(), ApiError> {
    put(c, "/recruit/form-fields", f.to_json()).map(|_| ())
}

pub fn delete_form_field(c: &Client, id: i64) -> Result<(), ApiError> {
    delete(c, "/recruit/form-fields", Some(json!({ "id": id }))).map(|_| ())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Section {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub media_url: String,
    pub items_json: String,
    pub position: i64,
    pub enabled: bool,
}

impl Section {
    fn from_json(v: &Value) -> Self {
        Self {
            id: json::i64(v, "id"),
            kind: json::str(v, "kind"),
            title: json::str(v, "title"),
            body: json::str(v, "body"),
            media_url: json::str(v, "media_url"),
            items_json: json::str(v, "items_json"),
            position: json::i64(v, "position"),
            enabled: json::bool(v, "enabled"),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "kind": self.kind,
            "title": self.title,
            "body": self.body,
            "media_url": self.media_url,
            "items_json": self.items_json,
            "position": self.position,
            "enabled": self.enabled,
        });
        if self.id > 0 {
            v["id"] = json!(self.id);
        }
        v
    }
}

pub fn sections(c: &Client) -> Result<Vec<Section>, ApiError> {
    let v = get(c, "/recruit/sections", &[])?;
    let mut out: Vec<Section> = json::list(&v, &["sections"])
        .iter()
        .map(Section::from_json)
        .collect();
    out.sort_by_key(|s| s.position);
    Ok(out)
}

/// Creates a section and returns its id when the server echoes it.
pub fn create_section(c: &Client, kind: &str) -> Result<Option<i64>, ApiError> {
    let v = post(
        c,
        "/recruit/sections",
        json!({ "kind": kind, "enabled": true }),
    )?;
    Ok(json::get(&v, "section")
        .map(|s| json::i64(s, "id"))
        .filter(|id| *id > 0))
}

pub fn update_section(c: &Client, s: &Section) -> Result<(), ApiError> {
    put(c, "/recruit/sections", s.to_json()).map(|_| ())
}

pub fn delete_section(c: &Client, id: i64) -> Result<(), ApiError> {
    delete(c, "/recruit/sections", Some(json!({ "id": id }))).map(|_| ())
}

pub fn reorder_sections(c: &Client, ids: &[i64]) -> Result<(), ApiError> {
    put(
        c,
        "/recruit/sections/reorder",
        json!({ "ordered_ids": ids }),
    )
    .map(|_| ())
}

/// Careers page branding. Kept as raw JSON so fields the desktop form does
/// not show are sent back unchanged.
pub fn customization(c: &Client) -> Result<Option<Value>, ApiError> {
    let v = get(c, "/recruit/customization", &[])?;
    Ok(json::get(&v, "customization")
        .filter(|c| c.is_object())
        .cloned())
}

pub fn save_customization(c: &Client, body: Value) -> Result<(), ApiError> {
    put(c, "/recruit/customization", body).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{CareerBody, Section};

    #[test]
    fn career_body_omits_id_and_empty_salary_on_create() {
        let v = CareerBody {
            title: "Chef".into(),
            salary_min: Some(10.0),
            ..Default::default()
        }
        .to_json();
        assert!(v.get("id").is_none());
        assert!(v.get("salary_max").is_none());
        assert_eq!(v["salary_min"], 10.0);
        let v = CareerBody {
            id: Some(4),
            ..Default::default()
        }
        .to_json();
        assert_eq!(v["id"], 4);
    }

    #[test]
    fn new_sections_have_no_id() {
        assert!(Section {
            kind: "faq".into(),
            ..Default::default()
        }
        .to_json()
        .get("id")
        .is_none());
    }
}

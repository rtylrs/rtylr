#[derive(Default)]
pub struct Lead {
    pub job_title: String,
    pub linkedin: String,
    pub industry: String,
    pub size: String,
    pub city: String,
    pub country: String,
    pub assigned: Option<i64>,
    pub value: Option<i64>,
    pub billing: String,
    pub status: String,
    pub reason: String,
    pub first: String,
    pub last: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub website: String,
    pub source: String,
    pub notes: String,
}
pub fn digits(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_digit)
        .take(32)
        .collect()
}
fn trim(value: &str, max: usize) -> String {
    value
        .trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .into()
}
impl Lead {
    pub fn changes(&mut self, current: &str) -> Result<(), SalesError> {
        self.normalize().map_err(SalesError::Invalid)?;
        if self.status.is_empty() {
            self.status = current.into()
        }
        if !matches!(
            self.status.as_str(),
            "new" | "attempting" | "connected" | "nurture" | "qualified" | "disqualified"
        ) {
            return Err(SalesError::Invalid(format!(
                "unknown lead status {:?}",
                self.status
            )));
        }
        if self.status == "qualified" && current != "qualified" {
            return Err(SalesError::Invalid("convert the lead to qualify it".into()));
        }
        if current == "qualified" && self.status != "qualified" {
            return Err(SalesError::Converted);
        }
        self.reason = trim(&self.reason, 255);
        if self.status == "disqualified" && self.reason.is_empty() {
            return Err(SalesError::Invalid(
                "a disqualified lead needs a reason".into(),
            ));
        }
        if self.status != "disqualified" {
            self.reason.clear()
        }
        Ok(())
    }
    pub fn normalize(&mut self) -> Result<(), String> {
        self.first = trim(&self.first, 100);
        self.last = trim(&self.last, 100);
        self.email = trim(&self.email, 255).to_lowercase();
        self.phone = trim(&self.phone, 50);
        self.company = trim(&self.company, 255);
        self.website = trim(&self.website, 255);
        self.source = trim(&self.source, 100);
        self.notes = self.notes.trim().into();
        if self.first.is_empty() && self.last.is_empty() && self.company.is_empty() {
            return Err("a lead needs a company or a person's name".into());
        }
        if !self.email.is_empty()
            && (!self
                .email
                .rsplit_once('@')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
                || self.email.contains([' ', '\t', '\r', '\n', ',', ';']))
        {
            return Err(format!("{:?} is not an email address", self.email));
        }
        if !self.phone.is_empty() && digits(&self.phone).is_empty() {
            return Err(format!("{:?} is not a phone number", self.phone));
        }
        self.job_title = trim(&self.job_title, 150);
        self.linkedin = trim(&self.linkedin, 255);
        self.industry = trim(&self.industry, 100);
        self.city = trim(&self.city, 100);
        self.country = trim(&self.country, 100);
        self.size = trim(&self.size, 50);
        if self.billing.is_empty() {
            self.billing = "one_time".into()
        }
        if !matches!(self.billing.as_str(), "one_time" | "monthly" | "yearly") {
            return Err("billing must be one_time, monthly or yearly".into());
        }
        if self.value.is_some_and(|v| v < 0) {
            return Err("value cannot be negative".into());
        }
        self.assigned = self.assigned.filter(|id| *id > 0);
        Ok(())
    }
    pub fn display_name(&self) -> String {
        if self.company.is_empty() {
            format!("{} {}", self.first, self.last).trim().into()
        } else {
            self.company.clone()
        }
    }
}
#[derive(Debug)]
pub enum SalesError {
    MissingImport,
    ImportClosed,
    DealHasContract,
    MissingContract,
    MissingPipeline,
    MissingStage,
    PipelineInUse,
    StageInUse,
    MissingTask,
    MissingDeal,
    MissingActivity,
    Immutable,
    Missing,
    Converted,
    Busy,
    Invalid(String),
    Storage,
}
pub mod contracts;
pub mod deals;
pub mod phone;
pub mod pipelines;
pub mod search;
pub mod timeline;
pub mod work;
pub struct Chunk {
    pub rows: Vec<(i32, Lead)>,
    pub fill: bool,
    pub assigned: Option<i64>,
    pub source: String,
}
impl From<sqlx::Error> for SalesError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub struct Handover {
    pub id: i64,
    pub previous: Option<i64>,
    pub title: String,
}
pub enum Bulk {
    Assign(Option<i64>),
    Status(String, String),
}
impl Bulk {
    pub fn parse(
        req: &voxie_contracts::contracts::crm::sales::v1::types::UpdateLeadsRequest,
    ) -> Result<Self, SalesError> {
        let invalid = |message: &str| SalesError::Invalid(message.into());
        if req.ids.len() > 1000 {
            return Err(invalid("update at most 1000 leads at a time"));
        }
        let user = req.assign_to.filter(|id| *id > 0);
        let assignment = user.is_some() || req.unassign;
        if !req.status.is_empty() {
            if !matches!(
                req.status.as_str(),
                "new" | "attempting" | "connected" | "nurture" | "disqualified"
            ) {
                return Err(invalid(
                    "leads can be set to new, attempting, connected, nurture or disqualified",
                ));
            }
            let reason = trim(&req.disqualify_reason, 255);
            if req.status == "disqualified" && reason.is_empty() {
                return Err(invalid("disqualifying needs a reason"));
            }
            if !assignment {
                return Ok(Self::Status(req.status.clone(), reason));
            }
        } else if assignment {
            return Ok(Self::Assign(if req.unassign { None } else { user }));
        }
        Err(invalid("choose either an assignee or a status"))
    }
}

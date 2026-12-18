//! Employees, staff, departments and locations. The list and detail calls
//! use the generated compatibility contract (`hr.compat.v1`), whose bodies
//! are untyped, so rows are parsed here.

use crate::json;
use rtylr_api::contracts::hr::compat::v1::{CompatibilityServiceClient, GetEmployeesQuery};
use rtylr_api::{ApiError, Client};
use serde_json::Value;

/// `/hr/employees` returns `hr.staff.v1.Staff` rows while older code typed
/// them as `EmployeePayload`; this reads either, like the web's
/// `normalizeEmployeeRecord`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Employee {
    pub id: i64,
    pub first_name: String,
    pub last_name: String,
    pub display_name: String,
    pub email: String,
    pub phone: String,
    pub job_title: String,
    pub contract_type: String,
    pub status: String,
    pub hire_date: String,
    pub department_id: i64,
    pub location_id: i64,
    pub manager_id: i64,
    pub user_id: i64,
    pub work_schedule_id: i64,
    pub monthly_salary: Option<f64>,
    pub hourly_rate: Option<f64>,
    pub currency: String,
    pub probation_end_date: String,
    pub raw: Value,
}

impl Employee {
    pub fn from_json(v: &Value) -> Self {
        let first_name = json::str(v, "first_name");
        let last_name = json::str(v, "last_name");
        let email = json::str(v, "email");
        let job_title = json::str(v, "job_title");
        let full = format!("{first_name} {last_name}").trim().to_string();
        let display_name = [full.as_str(), job_title.trim(), email.trim()]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_string();
        let contract_type = Some(json::str(v, "contract_type"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| json::str(v, "employment_type"));
        let hire_date = Some(json::date(v, "hire_date"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| json::date(v, "start_date"));
        let monthly_salary = json::opt_f64(v, "monthly_salary")
            .or_else(|| json::opt_f64(v, "salary").filter(|s| *s > 0.0));
        Self {
            id: json::i64(v, "id"),
            job_title: if job_title.is_empty() {
                display_name.clone()
            } else {
                job_title
            },
            first_name,
            last_name,
            display_name,
            email,
            phone: json::str(v, "phone"),
            contract_type,
            status: json::str(v, "status"),
            hire_date,
            department_id: json::i64(v, "department_id"),
            location_id: json::i64(v, "location_id"),
            manager_id: json::i64(v, "manager_id"),
            user_id: json::i64(v, "user_id"),
            work_schedule_id: json::i64(v, "work_schedule_id"),
            monthly_salary,
            hourly_rate: json::opt_f64(v, "hourly_rate"),
            currency: json::str(v, "currency"),
            probation_end_date: json::date(v, "probation_end_date"),
            raw: v.clone(),
        }
    }

    pub fn label(&self) -> String {
        if self.display_name.is_empty() {
            format!("#{}", self.id)
        } else {
            self.display_name.clone()
        }
    }

    /// Lower-cased text the web's client-side search matches against.
    pub fn haystack(&self) -> String {
        [
            &self.display_name,
            &self.first_name,
            &self.last_name,
            &self.email,
            &self.job_title,
            &self.contract_type,
            &self.status,
            &self.hire_date,
        ]
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
    }
}

#[derive(Debug, Clone, Default)]
pub struct EmployeePage {
    pub employees: Vec<Employee>,
    pub total: i64,
}

#[derive(Debug, Clone, Default)]
pub struct EmployeeFilter {
    pub limit: i64,
    pub offset: i64,
    pub department_id: Option<i64>,
    pub location_id: Option<i64>,
    pub status: Option<String>,
}

pub fn list_employees(c: &Client, f: &EmployeeFilter) -> Result<EmployeePage, ApiError> {
    let q = GetEmployeesQuery {
        limit: Some(f.limit as i32),
        offset: Some(f.offset as i32),
        department_id: f.department_id.map(|d| d.to_string()),
        location_id: f.location_id.map(|d| d.to_string()),
        status: f.status.clone(),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_employees(&q)?;
    let employees: Vec<Employee> = json::list(&v, &["employees"])
        .iter()
        .map(Employee::from_json)
        .collect();
    let total = json::get(&v, "total")
        .map(|_| json::i64(&v, "total"))
        .unwrap_or(employees.len() as i64);
    Ok(EmployeePage { employees, total })
}

/// Every employee, for pickers; pages through the list 200 at a time.
pub fn all_employees(c: &Client) -> Result<Vec<Employee>, ApiError> {
    let mut out = Vec::new();
    let mut f = EmployeeFilter {
        limit: 200,
        ..Default::default()
    };
    loop {
        let page = list_employees(c, &f)?;
        let n = page.employees.len() as i64;
        out.extend(page.employees);
        f.offset += f.limit;
        if n < f.limit || f.offset >= page.total {
            return Ok(out);
        }
    }
}

pub fn get_employee(c: &Client, id: i64) -> Result<Employee, ApiError> {
    let v = CompatibilityServiceClient(c).get_employee(id)?;
    Ok(Employee::from_json(json::get(&v, "employee").unwrap_or(&v)))
}

#[cfg(test)]
mod tests {
    use super::Employee;
    use serde_json::json;

    #[test]
    fn normalizes_staff_and_payload_shapes() {
        let staff = Employee::from_json(&json!({
            "id": "7", "first_name": "Rana", "last_name": "Haddad", "employment_type": "full_time",
            "start_date": "2024-02-01", "salary": 0
        }));
        assert_eq!(staff.id, 7);
        assert_eq!(staff.label(), "Rana Haddad");
        assert_eq!(staff.contract_type, "full_time");
        assert_eq!(staff.hire_date, "2024-02-01");
        assert_eq!(staff.monthly_salary, None);

        let payload = Employee::from_json(&json!({
            "id": 8, "job_title": "Chef", "contract_type": "part_time",
            "hire_date": "0001-01-01T00:00:00Z", "monthly_salary": 1200.5
        }));
        assert_eq!(payload.label(), "Chef");
        assert_eq!(payload.hire_date, "");
        assert_eq!(payload.monthly_salary, Some(1200.5));
        assert_eq!(Employee::from_json(&json!({"id": 9})).label(), "#9");
    }
}

// ---- Staff, departments, locations ------------------------------------------------

use rtylr_api::contracts::hr::department::v1::{
    CreateDepartmentRequest, DepartmentPayload, DepartmentServiceClient,
};
use rtylr_api::contracts::hr::leave::v1::{LeaveServiceClient, ListLeaveBalancesQuery};
use rtylr_api::contracts::hr::staff::v1::{
    ListStaffQuery, Staff, StaffServiceClient, UpdateStaffBody,
};

pub fn list_departments(c: &Client) -> Result<Vec<DepartmentPayload>, ApiError> {
    Ok(DepartmentServiceClient(c).list_departments()?.departments)
}

pub fn create_department(c: &Client, name: &str, description: &str) -> Result<i64, ApiError> {
    let body = CreateDepartmentRequest {
        name: name.into(),
        description: description.into(),
        ..Default::default()
    };
    Ok(DepartmentServiceClient(c)
        .create_department(&body)?
        .id
        .get())
}

pub fn list_staff(c: &Client, department_id: Option<i64>) -> Result<Vec<Staff>, ApiError> {
    let q = ListStaffQuery {
        search: Some(String::new()),
        department_id: Some(department_id.map(|d| d.to_string()).unwrap_or_default()),
        status: Some(String::new()),
    };
    Ok(StaffServiceClient(c).list_staff(&q)?.staff)
}

pub fn get_staff(c: &Client, id: i64) -> Result<Staff, ApiError> {
    Ok(StaffServiceClient(c).get_staff(id)?.staff)
}

/// `UpdateStaffBody` replaces the record, so the full current row goes back
/// with only the manager changed.
pub fn set_staff_manager(c: &Client, staff: &Staff, manager_staff_id: i64) -> Result<(), ApiError> {
    let body = UpdateStaffBody {
        address: staff.address.clone(),
        apps: staff.apps.clone(),
        bio: staff.bio.clone(),
        department_id: staff.department_id,
        email: staff.email.clone(),
        emergency_contact_name: staff.emergency_contact_name.clone(),
        emergency_contact_phone: staff.emergency_contact_phone.clone(),
        employment_type: staff.employment_type.clone(),
        end_date: staff.end_date.clone(),
        first_name: staff.first_name.clone(),
        hourly_rate: staff.hourly_rate,
        last_name: staff.last_name.clone(),
        manager_staff_id: manager_staff_id.into(),
        notes: staff.notes.clone(),
        overtime_rate: staff.overtime_rate,
        phone: staff.phone.clone(),
        photo_url: staff.photo_url.clone(),
        role: staff.role.clone(),
        salary: staff.salary,
        status: staff.status.clone(),
    };
    StaffServiceClient(c).update_staff(staff.id.get(), &body)?;
    Ok(())
}

pub fn staff_name(s: &Staff) -> String {
    let full = format!("{} {}", s.first_name, s.last_name)
        .trim()
        .to_string();
    if full.is_empty() {
        s.email.clone()
    } else {
        full
    }
}

/// Staff with their department names, as the web's `useStaff` builds them.
#[derive(Debug, Clone)]
pub struct StaffDirectory {
    pub staff: Vec<Staff>,
    pub departments: Vec<DepartmentPayload>,
}

impl StaffDirectory {
    pub fn department_name(&self, id: i64) -> String {
        self.departments
            .iter()
            .find(|d| d.id.get() == id)
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }
}

pub fn staff_directory(c: &Client) -> Result<StaffDirectory, ApiError> {
    Ok(StaffDirectory {
        staff: list_staff(c, None)?,
        departments: list_departments(c)?,
    })
}

/// One department card: its staff (fetched per department, like the web) and
/// manager. A department whose staff call fails still shows, with no members.
#[derive(Debug, Clone)]
pub struct DepartmentSummary {
    pub department: DepartmentPayload,
    pub members: Vec<Staff>,
}

pub fn department_summaries(c: &Client) -> Result<(Vec<DepartmentSummary>, Vec<Staff>), ApiError> {
    let departments = list_departments(c)?;
    let mut all = Vec::new();
    let mut out = Vec::new();
    for d in departments {
        let members = list_staff(c, Some(d.id.get())).unwrap_or_default();
        all.extend(members.iter().cloned());
        out.push(DepartmentSummary {
            department: d,
            members,
        });
    }
    Ok((out, all))
}

/// `POST /hr/locations` (compat). The contract service is not mounted on the
/// server, which is why the web uses this path too.
pub fn create_location(c: &Client, name: &str, address: &str) -> Result<i64, ApiError> {
    let mut body = serde_json::json!({ "name": name });
    if !address.is_empty() {
        body["address"] = Value::String(address.into());
    }
    let v = CompatibilityServiceClient(c).create_location(&body)?;
    Ok(json::get(&v, "location")
        .map(|l| json::i64(l, "id"))
        .unwrap_or(0))
}

/// `POST /hr/employees` with the web's `toCreateEmployeePayload` fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewEmployee {
    pub user_id: i64,
    pub department_id: i64,
    pub location_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub contract_type: String,
    pub monthly_salary: Option<f64>,
    pub hourly_rate: Option<f64>,
    pub hire_date: String,
}

impl NewEmployee {
    pub fn payload(&self) -> Value {
        let mut v = serde_json::json!({
            "department_id": self.department_id,
            "location_id": self.location_id,
            "first_name": self.first_name,
            "last_name": self.last_name,
            "email": self.email,
            "employment_type": self.contract_type,
            "start_date": self.hire_date,
        });
        if self.user_id > 0 {
            v["user_id"] = self.user_id.into();
        }
        if let Some(s) = self.monthly_salary {
            v["salary"] = s.into();
        }
        if let Some(h) = self.hourly_rate {
            v["hourly_rate"] = h.into();
        }
        v
    }
}

pub fn create_employee(c: &Client, e: &NewEmployee) -> Result<(), ApiError> {
    CompatibilityServiceClient(c).create_employee(&e.payload())?;
    Ok(())
}

// ---- Documents, training, benefits, leave for profiles -----------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmployeeDocument {
    pub id: i64,
    pub employee_id: i64,
    pub name: String,
    pub document_type: String,
    pub storage_mode: String,
    pub expiry_date: String,
}

impl EmployeeDocument {
    fn from_json(v: &Value) -> Self {
        let name = Some(json::str(v, "name"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| json::str(v, "title"));
        Self {
            id: json::i64(v, "id"),
            employee_id: json::i64(v, "employee_id").max(json::i64(v, "staff_id")),
            name,
            document_type: Some(json::str(v, "document_type"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| json::str(v, "type")),
            storage_mode: json::str(v, "storage_mode"),
            expiry_date: Some(json::date(v, "expiry_date"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| json::date(v, "expires_at")),
        }
    }
}

pub fn employee_documents(c: &Client, employee_id: i64) -> Result<Vec<EmployeeDocument>, ApiError> {
    let q = rtylr_api::contracts::hr::compat::v1::GetDocumentsQuery {
        employee_id: Some(employee_id.to_string()),
        ..Default::default()
    };
    let v = CompatibilityServiceClient(c).get_documents(&q)?;
    Ok(json::list(&v, &["documents", "items"])
        .iter()
        .map(EmployeeDocument::from_json)
        .collect())
}

#[derive(Debug, Clone, Default)]
pub struct NamedItem {
    pub id: i64,
    pub staff_id: i64,
    pub name: String,
    pub progress: f64,
}

/// Everything a staff profile shows next to the staff record. Each section
/// keeps its own result so one failing call does not blank the page.
#[derive(Debug, Clone)]
pub struct ProfileExtras {
    pub documents: Result<Vec<EmployeeDocument>, ApiError>,
    pub training: Result<Vec<NamedItem>, ApiError>,
    pub benefits: Result<Vec<NamedItem>, ApiError>,
    pub leave: Option<Result<Vec<LeaveBalance>, ApiError>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeaveBalance {
    pub leave_type: String,
    pub entitled: f64,
    pub used: f64,
    pub pending: f64,
    pub remaining: f64,
}

fn all_documents(c: &Client) -> Result<Vec<EmployeeDocument>, ApiError> {
    let v = CompatibilityServiceClient(c).get_documents(&Default::default())?;
    Ok(json::list(&v, &["documents", "items"])
        .iter()
        .map(EmployeeDocument::from_json)
        .collect())
}

/// `GET /hr/training?type=progress` (no contract).
fn training_progress(c: &Client) -> Result<Vec<NamedItem>, ApiError> {
    let v = crate::api::get(c, "/hr/training", &[("type", "progress".into())])?;
    Ok(json::list(&v, &["progress", "items"])
        .iter()
        .map(|r| NamedItem {
            id: json::i64(r, "id"),
            staff_id: json::i64(r, "staff_id"),
            name: json::str(r, "course_name"),
            progress: json::f64(r, "progress"),
        })
        .collect())
}

/// `GET /hr/benefits?type=enrollments` (no contract).
fn benefit_enrollments(c: &Client) -> Result<Vec<NamedItem>, ApiError> {
    let v = crate::api::get(c, "/hr/benefits", &[("type", "enrollments".into())])?;
    Ok(json::list(&v, &["enrollments", "items"])
        .iter()
        .map(|r| NamedItem {
            id: json::i64(r, "id"),
            staff_id: json::i64(r, "staff_id"),
            name: json::str(r, "plan_name"),
            progress: 0.0,
        })
        .collect())
}

/// hr_staff and hr_employees have separate ids; balances are keyed by the
/// employee, found by email as the web does.
fn leave_balances_for_email(c: &Client, email: &str) -> Result<Vec<LeaveBalance>, ApiError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() {
        return Ok(vec![]);
    }
    let page = list_employees(
        c,
        &EmployeeFilter {
            limit: 100,
            ..Default::default()
        },
    )?;
    let Some(emp) = page
        .employees
        .iter()
        .find(|e| e.email.trim().to_lowercase() == email)
    else {
        return Ok(vec![]);
    };
    let leave = LeaveServiceClient(c);
    let types = leave.list_leave_types()?.leave_types;
    let balances = leave
        .list_leave_balances(&ListLeaveBalancesQuery {
            employee_id: Some(emp.id.into()),
            year: None,
        })?
        .balances;
    Ok(balances
        .into_iter()
        .map(|b| LeaveBalance {
            leave_type: types
                .iter()
                .find(|t| t.id == b.leave_type_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| format!("#{}", b.leave_type_id.get())),
            entitled: b.entitled_days,
            used: b.used_days,
            pending: b.pending_days,
            remaining: b.remaining_days,
        })
        .collect())
}

pub fn profile_extras(c: &Client, staff_id: i64, email: &str, with_leave: bool) -> ProfileExtras {
    ProfileExtras {
        documents: all_documents(c).map(|d| {
            d.into_iter()
                .filter(|d| d.employee_id == staff_id)
                .collect()
        }),
        training: training_progress(c)
            .map(|d| d.into_iter().filter(|d| d.staff_id == staff_id).collect()),
        benefits: benefit_enrollments(c)
            .map(|d| d.into_iter().filter(|d| d.staff_id == staff_id).collect()),
        leave: with_leave.then(|| leave_balances_for_email(c, email)),
    }
}

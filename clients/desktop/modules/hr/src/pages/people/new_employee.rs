//! `/hr/employees/new` (web `NewEmployee` + `CreateLocationForm`).

use crate::api::people::{self as api, NewEmployee};
use crate::config::gated;
use crate::logic;
use crate::ui::{self, Choice, ChoiceState};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::InputState,
};
use rtylr_api::contracts::hr::department::v1::DepartmentPayload;
use rtylr_ui::prelude::*;
use std::collections::BTreeMap;

pub fn new_employee(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| NewEmployeePage::new(window, cx)).into()
    })
}

/// Raw form text, validated by [`validate`] like the web's `employeeSchema`.
#[derive(Debug, Clone, Default)]
pub struct EmployeeForm {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub job_title: String,
    pub user_id: String,
    pub department_id: Option<String>,
    pub location_id: String,
    pub hire_date: String,
    pub currency: String,
    pub contract_type: String,
    pub status: String,
    pub monthly_salary: String,
    pub hourly_rate: String,
}

pub type FieldErrors = BTreeMap<&'static str, String>;

fn plausible_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !s.contains(char::is_whitespace)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

fn positive_int(s: &str) -> Option<i64> {
    s.trim().parse::<i64>().ok().filter(|n| *n > 0)
}

/// Optional positive number; `Err` when text is present but not positive.
fn optional_positive(s: &str) -> Result<Option<f64>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
        .map(Some)
        .ok_or(())
}

pub fn validate(f: &EmployeeForm) -> Result<NewEmployee, FieldErrors> {
    let mut errors = FieldErrors::new();
    let required = t("hrCommon.required");
    for (key, value) in [
        ("first_name", &f.first_name),
        ("last_name", &f.last_name),
        ("job_title", &f.job_title),
    ] {
        if value.trim().is_empty() {
            errors.insert(key, required.clone());
        }
    }
    if !plausible_email(f.email.trim()) {
        errors.insert("email", t("desktopHr.people.invalidEmail"));
    }
    let user_id = if f.user_id.trim().is_empty() {
        0
    } else {
        match f.user_id.trim().parse::<i64>() {
            Ok(n) if n >= 0 => n,
            _ => {
                errors.insert("user_id", t("desktopHr.people.invalidNumber"));
                0
            }
        }
    };
    let department_id = f.department_id.as_deref().and_then(positive_int);
    if department_id.is_none() {
        errors.insert("department_id", required.clone());
    }
    let location_id = positive_int(&f.location_id);
    if location_id.is_none() {
        errors.insert("location_id", required.clone());
    }
    if logic::parse_date(&f.hire_date).is_none() {
        errors.insert("hire_date", t("desktopHr.people.invalidDate"));
    }
    let currency = f.currency.trim();
    if currency.chars().count() != 3 {
        errors.insert("currency", t("desktopHr.people.invalidCurrency"));
    }
    if !["full_time", "part_time", "freelancer"].contains(&f.contract_type.as_str()) {
        errors.insert("contract_type", required.clone());
    }
    if !["active", "probation", "inactive", "terminated"].contains(&f.status.as_str()) {
        errors.insert("status", required.clone());
    }
    let salary = optional_positive(&f.monthly_salary).unwrap_or_else(|_| {
        errors.insert("monthly_salary", t("desktopHr.people.invalidNumber"));
        None
    });
    let hourly = optional_positive(&f.hourly_rate).unwrap_or_else(|_| {
        errors.insert("hourly_rate", t("desktopHr.people.invalidNumber"));
        None
    });
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(NewEmployee {
        user_id,
        department_id: department_id.unwrap_or_default(),
        location_id: location_id.unwrap_or_default(),
        first_name: f.first_name.trim().into(),
        last_name: f.last_name.trim().into(),
        email: f.email.trim().into(),
        contract_type: f.contract_type.clone(),
        monthly_salary: salary,
        hourly_rate: hourly,
        hire_date: f
            .hire_date
            .trim()
            .get(..10)
            .unwrap_or(f.hire_date.trim())
            .into(),
    })
}

struct Inputs {
    first_name: Entity<InputState>,
    last_name: Entity<InputState>,
    email: Entity<InputState>,
    job_title: Entity<InputState>,
    user_id: Entity<InputState>,
    location_id: Entity<InputState>,
    hire_date: Entity<InputState>,
    currency: Entity<InputState>,
    monthly_salary: Entity<InputState>,
    hourly_rate: Entity<InputState>,
    location_name: Entity<InputState>,
    location_address: Entity<InputState>,
}

struct NewEmployeePage {
    inputs: Inputs,
    department: Entity<ChoiceState>,
    contract: Entity<ChoiceState>,
    status: Entity<ChoiceState>,
    account_mode: Entity<ChoiceState>,
    departments: Loadable<Vec<DepartmentPayload>>,
    existing_user_ids: Vec<i64>,
    errors: FieldErrors,
    saving: bool,
    location_open: bool,
    location_error: Option<String>,
    location_saving: bool,
    created_location: Option<String>,
    _tasks: Vec<Task<()>>,
    _save: Option<Task<()>>,
}

impl NewEmployeePage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs = Inputs {
            first_name: ui::input(window, cx, ""),
            last_name: ui::input(window, cx, ""),
            email: ui::input(window, cx, ""),
            job_title: ui::input(window, cx, ""),
            user_id: ui::input_with(window, cx, "0"),
            location_id: ui::input_with(window, cx, "0"),
            hire_date: ui::input_with(window, cx, logic::iso(format::today())),
            currency: ui::input_with(window, cx, crate::config::currency()),
            monthly_salary: ui::input(window, cx, ""),
            hourly_rate: ui::input(window, cx, ""),
            location_name: ui::input(
                window,
                cx,
                t("hrEmployees.form.createLocation.namePlaceholder"),
            ),
            location_address: ui::input(
                window,
                cx,
                t("hrEmployees.form.createLocation.addressPlaceholder"),
            ),
        };
        let department = ui::select(vec![], None, window, cx);
        let contract = ui::select(
            ["full_time", "part_time", "freelancer"]
                .iter()
                .map(|c| Choice::t(*c, &format!("hrEmployees.contractTypes.{c}")))
                .collect(),
            Some("full_time"),
            window,
            cx,
        );
        let status = ui::select(
            ["active", "probation", "inactive", "terminated"]
                .iter()
                .map(|s| Choice::t(*s, &format!("hrEmployees.statuses.{s}")))
                .collect(),
            Some("active"),
            window,
            cx,
        );
        let account_mode = ui::select(
            vec![
                Choice::t("hr_created", "hrEmployees.form.hrCreated"),
                Choice::t("invite_link", "hrEmployees.form.inviteLink"),
            ],
            Some("hr_created"),
            window,
            cx,
        );
        let mut this = Self {
            inputs,
            department,
            contract,
            status,
            account_mode,
            departments: Loadable::Loading,
            existing_user_ids: vec![],
            errors: FieldErrors::new(),
            saving: false,
            location_open: false,
            location_error: None,
            location_saving: false,
            created_location: None,
            _tasks: vec![],
            _save: None,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.departments = Loadable::Loading;
        let deps = spawn_api_in(window, cx, api::list_departments, |this, r, window, cx| {
            if let Ok(list) = &r {
                let mut choices = vec![Choice::new("", t("hrEmployees.form.selectDepartment"))];
                choices.extend(
                    list.iter()
                        .map(|d| Choice::new(d.id.get().to_string(), d.name.clone())),
                );
                ui::set_choices(&this.department, choices, None, window, cx);
            }
            this.departments = r.into();
        });
        let existing = spawn_api(
            cx,
            |c| {
                api::list_employees(
                    c,
                    &api::EmployeeFilter {
                        limit: 1000,
                        ..Default::default()
                    },
                )
            },
            |this, r, _| {
                // Only used for the duplicate check; the server still rejects
                // duplicates if this list could not be loaded.
                if let Ok(page) = r {
                    this.existing_user_ids = page
                        .employees
                        .iter()
                        .map(|e| e.user_id)
                        .filter(|u| *u > 0)
                        .collect();
                }
            },
        );
        self._tasks = vec![deps, existing];
    }

    fn form(&self, cx: &App) -> EmployeeForm {
        let i = &self.inputs;
        EmployeeForm {
            first_name: ui::text(&i.first_name, cx),
            last_name: ui::text(&i.last_name, cx),
            email: ui::text(&i.email, cx),
            job_title: ui::text(&i.job_title, cx),
            user_id: ui::text(&i.user_id, cx),
            department_id: ui::selected(&self.department, cx),
            location_id: ui::text(&i.location_id, cx),
            hire_date: ui::text(&i.hire_date, cx),
            currency: ui::text(&i.currency, cx),
            contract_type: ui::selected(&self.contract, cx).unwrap_or_default(),
            status: ui::selected(&self.status, cx).unwrap_or_default(),
            monthly_salary: ui::text(&i.monthly_salary, cx),
            hourly_rate: ui::text(&i.hourly_rate, cx),
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let payload = match validate(&self.form(cx)) {
            Ok(p) => p,
            Err(errors) => {
                self.errors = errors;
                cx.notify();
                return;
            }
        };
        self.errors.clear();
        if payload.user_id > 0 && self.existing_user_ids.contains(&payload.user_id) {
            notify::error(window, t("hrEmployees.form.duplicateUserId"), cx);
            return;
        }
        self.saving = true;
        self._save = Some(spawn_api_in(
            window,
            cx,
            move |c| api::create_employee(c, &payload),
            |this, r, window, cx| {
                this.saving = false;
                match r {
                    Ok(()) => {
                        notify::success(window, t("hrEmployees.created"), cx);
                        router::replace("/hr/employees", cx);
                    }
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        ));
        cx.notify();
    }

    fn create_location(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = ui::text(&self.inputs.location_name, cx);
        let address = ui::text(&self.inputs.location_address, cx);
        if name.is_empty() {
            self.location_error = Some(t("hrCommon.required"));
            cx.notify();
            return;
        }
        self.location_error = None;
        self.location_saving = true;
        let task = spawn_api_in(
            window,
            cx,
            {
                let name = name.clone();
                move |c| api::create_location(c, &name, &address)
            },
            move |this, r, window, cx| {
                this.location_saving = false;
                match r {
                    Ok(id) if id > 0 => {
                        ui::set_text(&this.inputs.location_id, id.to_string(), window, cx);
                        ui::set_text(&this.inputs.location_name, "", window, cx);
                        ui::set_text(&this.inputs.location_address, "", window, cx);
                        this.created_location = Some(name.clone());
                        this.location_open = false;
                    }
                    Ok(_) => notify::error(window, t("hrErrors.generic"), cx),
                    Err(e) => notify::api_error(window, &e, cx),
                }
            },
        );
        self._tasks.push(task);
        cx.notify();
    }

    fn err(&self, key: &str) -> Option<SharedString> {
        self.errors.get(key).cloned().map(Into::into)
    }

    fn location_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        widgets::card(cx)
            .child(widgets::section_title(
                t("hrEmployees.form.createLocation.title"),
                cx,
            ))
            .child(ui::text_field(
                t("hrEmployees.form.createLocation.name"),
                &self.inputs.location_name,
                self.location_error.clone().map(Into::into),
                cx,
            ))
            .child(ui::text_field(
                t("hrEmployees.form.createLocation.address"),
                &self.inputs.location_address,
                None,
                cx,
            ))
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("loc-cancel")
                            .ghost()
                            .small()
                            .label(t("hrCommon.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.location_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("loc-save")
                            .primary()
                            .small()
                            .loading(self.location_saving)
                            .disabled(self.location_saving)
                            .label(t("hrEmployees.form.createLocation.submit"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.create_location(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn grid(children: Vec<AnyElement>, cx: &App) -> Div {
    h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_4()
        .children(children.into_iter().map(|c| div().w(px(320.)).child(c)))
}

impl Render for NewEmployeePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i = &self.inputs;
        let department_field = match &self.departments {
            Loadable::Failed(e) => widgets::field(
                t("hrEmployees.form.departmentId"),
                widgets::inline_error(error_message(e), cx),
                None,
                cx,
            )
            .into_any_element(),
            _ => ui::select_field(
                t("hrEmployees.form.departmentId"),
                &self.department,
                self.err("department_id"),
                cx,
            ),
        };
        let location_field = widgets::field(
            t("hrEmployees.form.locationId"),
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .child(gpui_kit::component::input::Input::new(&i.location_id)),
                )
                .child(
                    Button::new("new-location")
                        .outline()
                        .small()
                        .label(t("hrEmployees.form.createLocation.trigger"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.location_open = true;
                            cx.notify();
                        })),
                ),
            self.err("location_id"),
            cx,
        )
        .into_any_element();
        let mut fields = vec![
            ui::text_field(
                t("hrEmployees.form.firstName"),
                &i.first_name,
                self.err("first_name"),
                cx,
            ),
            ui::text_field(
                t("hrEmployees.form.lastName"),
                &i.last_name,
                self.err("last_name"),
                cx,
            ),
            ui::text_field(t("hrEmployees.form.email"), &i.email, self.err("email"), cx),
            ui::text_field(
                t("hrEmployees.form.jobTitle"),
                &i.job_title,
                self.err("job_title"),
                cx,
            ),
            ui::text_field(
                t("hrEmployees.form.userId"),
                &i.user_id,
                self.err("user_id"),
                cx,
            ),
            department_field,
            location_field,
            ui::text_field(
                t("hrEmployees.form.hireDate"),
                &i.hire_date,
                self.err("hire_date"),
                cx,
            ),
            ui::text_field(
                t("hrEmployees.form.currency"),
                &i.currency,
                self.err("currency"),
                cx,
            ),
            ui::select_field(
                t("hrEmployees.form.contractType"),
                &self.contract,
                self.err("contract_type"),
                cx,
            ),
            ui::select_field(
                t("hrEmployees.form.status"),
                &self.status,
                self.err("status"),
                cx,
            ),
            ui::select_field(
                t("hrEmployees.form.accountCreationMode"),
                &self.account_mode,
                None,
                cx,
            ),
        ];
        fields.push(ui::text_field(
            t("hrEmployees.form.monthlySalary"),
            &i.monthly_salary,
            self.err("monthly_salary"),
            cx,
        ));
        fields.push(ui::text_field(
            t("hrEmployees.form.hourlyRate"),
            &i.hourly_rate,
            self.err("hourly_rate"),
            cx,
        ));
        let created = self.created_location.clone();
        let actions = h_flex()
            .flex_row_dir(cx)
            .justify_end()
            .gap_2()
            .child(
                Button::new("cancel")
                    .outline()
                    .label(t("hrCommon.cancel"))
                    .on_click(|_, _, cx| navigate("/hr/employees", cx)),
            )
            .child(
                Button::new("submit")
                    .primary()
                    .loading(self.saving)
                    .disabled(self.saving)
                    .label(t("hrEmployees.form.submit"))
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );
        let location_panel = self.location_open.then(|| self.location_panel(cx));
        widgets::page(
            "hr-new-employee",
            v_flex()
                .items_start()
                .gap_2()
                .child(ui::back_button("/hr/employees"))
                .child(widgets::page_header(
                    t("hrEmployees.form.title"),
                    None,
                    vec![],
                    cx,
                )),
            v_flex().gap_4().children(location_panel).child(
                widgets::card(cx)
                    .child(grid(fields, cx))
                    .when_some(created, |d, name| {
                        d.child(widgets::muted(
                            t_args(
                                "hrEmployees.form.createLocation.created",
                                &[("name", &name)],
                            ),
                            cx,
                        ))
                    })
                    .child(actions),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{validate, EmployeeForm};

    fn valid() -> EmployeeForm {
        EmployeeForm {
            first_name: "Lina".into(),
            last_name: "Haddad".into(),
            email: "lina@example.com".into(),
            job_title: "Chef".into(),
            user_id: "0".into(),
            department_id: Some("3".into()),
            location_id: "5".into(),
            hire_date: "2026-01-15".into(),
            currency: "USD".into(),
            contract_type: "full_time".into(),
            status: "active".into(),
            monthly_salary: String::new(),
            hourly_rate: "12.5".into(),
        }
    }

    #[test]
    fn accepts_a_complete_form() {
        let e = validate(&valid()).expect("valid");
        assert_eq!(e.department_id, 3);
        assert_eq!(e.location_id, 5);
        assert_eq!(e.monthly_salary, None);
        assert_eq!(e.hourly_rate, Some(12.5));
        let p = e.payload();
        assert!(p.get("user_id").is_none());
        assert_eq!(p["employment_type"], "full_time");
    }

    #[test]
    fn reports_each_invalid_field() {
        let mut f = valid();
        f.first_name = " ".into();
        f.email = "not-an-email".into();
        f.department_id = None;
        f.location_id = "0".into();
        f.hire_date = "15/01/2026".into();
        f.currency = "US".into();
        f.monthly_salary = "-3".into();
        f.user_id = "-1".into();
        let errors = validate(&f).expect_err("invalid");
        for key in [
            "first_name",
            "email",
            "department_id",
            "location_id",
            "hire_date",
            "currency",
            "monthly_salary",
            "user_id",
        ] {
            assert!(errors.contains_key(key), "missing error for {key}");
        }
        assert!(!errors.contains_key("last_name"));
    }
}

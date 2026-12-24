use super::*;
use crate::domain::{Caller, DayError, LineChange};
use crate::{domain::valid_mode, old, time};
use onion_platform::dates::parse_date_strict;
pub async fn add(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: time::CreateWorkDayLineRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("work_day_id", &raw)?;
    c.required("client_key", &f.client_key);
    let input = time::UpdateWorkDayLineRequest {
        id: 0,
        project_id: f.project_id,
        task_id: f.task_id,
        work_type_id: f.work_type_id,
        work_mode: f.work_mode,
        duration_minutes: f.duration_minutes,
        description: f.description,
        is_billable: f.is_billable,
    };
    change(&s, &u, c, LineChange::Create(id, f.client_key, input)).await
}
pub async fn edit(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: time::UpdateWorkDayLineRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    change(&s, &u, c, LineChange::Edit(id, f)).await
}
pub async fn remove(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    change(&s, &u, c, LineChange::Remove(id)).await
}
async fn change(
    s: &Workspaces,
    u: &AuthUser,
    mut c: ContractChecks,
    op: LineChange,
) -> Result<Response, Response> {
    let fields = match &op {
        LineChange::Create(_, _, f) | LineChange::Edit(_, f) => Some(f),
        _ => None,
    };
    if let Some(f) = fields {
        c.required_positive("duration_minutes", f.duration_minutes.map(i64::from));
        c.required("description", &f.description);
    }
    c.finish()?;
    let b = business(s, u).await?;
    if let Some(f) = fields {
        if f.work_mode
            .as_deref()
            .is_some_and(|m| !m.is_empty() && !valid_mode(m))
        {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid work type",
            ));
        }
        if f.project_id.unwrap_or_default() <= 0 {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Project is required",
            ));
        }
    }
    let result = s
        .change_line(Caller::for_user(b, u), op)
        .await
        .map_err(|e| match e {
            DayError::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Work day not found"),
            DayError::MissingLine => {
                onekit_error_response(StatusCode::NOT_FOUND, "time entry not found")
            }
            DayError::Locked => onekit_error_response(StatusCode::CONFLICT, "Work day is locked"),
            DayError::Denied => denied(),
            DayError::Database(_) => internal(),
        })?;
    Ok(match result {
        Some(l) => json_response(
            StatusCode::OK,
            &old::UpdateWorkDayLineResponse {
                line: Some(Box::new(l)),
            },
        ),
        None => json_response(
            StatusCode::OK,
            &old::DeleteWorkDayLineResponse {
                message: "deleted".into(),
            },
        ),
    })
}
pub async fn team<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let mut c = ContractChecks::default();
    let workspace = if V2 {
        None
    } else {
        let w = optional(q, "workspace_id")?;
        c.required_positive("workspace_id", w);
        w
    };
    let p = page(q)?;
    let (from, to) = bounds(q, c)?;
    let b = business(&s, &u).await?;
    if let Some(id) = workspace {
        if !s.admin(b, id, &u).await {
            return Err(denied());
        }
    }
    let fail = || {
        if V2 {
            failure("Failed to list team work days")
        } else {
            internal()
        }
    };
    let (work_days, total) = s
        .store
        .team_days(
            Caller::for_user(b, &u),
            workspace,
            parse_date_strict(&from).ok_or_else(fail)?,
            parse_date_strict(&to).ok_or_else(fail)?,
            &p,
        )
        .await
        .map_err(|_| fail())?;
    let pagination = Some(Box::new(p.response(total, work_days.len())));
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &time::ListTeamWorkDaysResponse {
                work_days: work_days.into_iter().map(modern).collect(),
                pagination,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &old::ListWorkDaysForWorkspaceResponse {
                work_days,
                pagination,
            },
        )
    })
}
pub(super) fn bounds(q: Option<&str>, mut c: ContractChecks) -> Result<(String, String), Response> {
    let (from, to) = range_dates(q);
    c.required("from", &from);
    c.required("to", &to);
    c.finish()?;
    Ok((from, to))
}
/// The range's dates. The contract and its generated clients name them `from`
/// and `to`; `from_date` and `to_date` are still read for older callers.
fn range_dates(q: Option<&str>) -> (String, String) {
    let read = |name, legacy| {
        first_query_value(q, name)
            .filter(|v| !v.is_empty())
            .or_else(|| first_query_value(q, legacy))
            .unwrap_or_default()
    };
    (read("from", "from_date"), read("to", "to_date"))
}
pub async fn planned(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    use crate::domain::planning::{distribute, weekdays};
    let q = q.as_deref();
    let (from, to) = bounds(q, ContractChecks::default())?;
    let b = business(&s, &u).await?;
    let invalid = || {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "from and to must be dates no more than 62 days apart",
        )
    };
    let from = parse_date_strict(&from).ok_or_else(invalid)?;
    let to = parse_date_strict(&to).ok_or_else(invalid)?;
    let working =
        weekdays(&first_query_value(q, "working_days").unwrap_or_default()).ok_or_else(|| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                "working_days must be ISO weekdays 1 to 7",
            )
        })?;
    if !(0..=62).contains(&(to - from).num_days())
        || from.to_string() == "0001-01-01"
        || to.to_string() == "0001-01-01"
    {
        return Err(invalid());
    }
    let caller = Caller::for_user(b, &u);
    let (projects, people) = s
        .store
        .managed_roster(caller, true)
        .await
        .map_err(|_| internal())?;
    let mut tasks = s
        .store
        .planned_tasks(caller, projects, from, to)
        .await
        .map_err(|_| internal())?;
    let days = distribute(&mut tasks, from, to, working);
    Ok(json_response(
        StatusCode::OK,
        &time::ListPlannedWorkloadResponse {
            days,
            tasks,
            everyone: people.is_empty(),
            people,
        },
    ))
}
fn internal() -> Response {
    failure("Internal server error")
}
fn date(raw: &str) -> Result<chrono::NaiveDate, Response> {
    parse_date_strict(raw).ok_or_else(internal)
}
fn own(u: &AuthUser, id: Option<i64>) -> Result<(), Response> {
    if id.is_some_and(|id| id > 0 && id != u.user_id) {
        return Err(denied());
    }
    Ok(())
}
fn modern(d: old::WorkDay) -> time::WorkDay {
    time::WorkDay {
        id: d.id,
        employee_id: d.employee_id,
        user_id: d.user_id,
        date: d.date,
        timezone: d.timezone,
        work_mode: d.work_mode,
        start_time: Some(d.start_time.unwrap_or_default()),
        end_time: Some(d.end_time.unwrap_or_default()),
        break_minutes: d.break_minutes,
        status: d.status,
        clocked_minutes: d.clocked_minutes,
        logged_minutes: d.logged_minutes,
        gap_minutes: d.gap_minutes,
        ..Default::default()
    }
}
fn modern_line(l: old::WorkDayLine) -> time::WorkDayLine {
    time::WorkDayLine {
        id: l.id,
        work_day_id: l.work_day_id,
        project_id: l.project_id,
        task_id: l.task_id,
        work_type_id: l.work_type_id,
        work_mode: l.work_mode,
        description: l.description,
        duration_minutes: l.duration_minutes,
        is_billable: l.is_billable,
        status: l.status,
        client_key: l.client_key,
        logged_by: l.logged_by,
        created_at: l.created_at,
        updated_at: l.updated_at,
    }
}
pub async fn read<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let raw = first_query_value(q, "date").unwrap_or_default();
    let employee = optional(q, "employee_id")?;
    let mut c = ContractChecks::default();
    c.required("date", &raw);
    c.finish()?;
    own(&u, employee)?;
    let b = business(&s, &u).await?;
    let (d, lines) = s
        .store
        .work_day(b, u.user_id, date(&raw)?)
        .await
        .map_err(|_| internal())?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &time::GetWorkDayResponse {
                work_day: d.map(modern).map(Box::new),
                lines: lines.into_iter().map(modern_line).collect(),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &old::GetWorkDayResponse {
                work_day: d.map(Box::new),
                lines,
            },
        )
    })
}
pub async fn save<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: time::UpsertWorkDayRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("date", &f.date);
    c.required("timezone", &f.timezone);
    c.required("work_mode", &f.work_mode);
    c.finish()?;
    own(&u, f.employee_id)?;
    let b = business(&s, &u).await?;
    if !valid_mode(&f.work_mode) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid work type",
        ));
    }
    let d = s
        .store
        .save_day(b, u.user_id, date(&f.date)?, f)
        .await
        .map_err(|_| internal())?
        .ok_or_else(|| onekit_error_response(StatusCode::CONFLICT, "Work day is locked"))?;
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &time::UpsertWorkDayResponse {
                work_day: Some(Box::new(modern(d))),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &old::UpsertWorkDayResponse {
                work_day: Some(Box::new(d)),
            },
        )
    })
}
pub async fn range<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let employee = optional(q, "employee_id")?;
    let p = page(q)?;
    let (from, to) = bounds(q, ContractChecks::default())?;
    own(&u, employee)?;
    let b = business(&s, &u).await?;
    let (work_days, total) = s
        .store
        .days(b, u.user_id, date(&from)?, date(&to)?, &p)
        .await
        .map_err(|_| internal())?;
    let pagination = Some(Box::new(p.response(total, work_days.len())));
    Ok(if V2 {
        json_response(
            StatusCode::OK,
            &time::ListWorkDaysResponse {
                work_days: work_days.into_iter().map(modern).collect(),
                pagination,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &old::ListWorkDaysResponse {
                work_days,
                pagination,
            },
        )
    })
}

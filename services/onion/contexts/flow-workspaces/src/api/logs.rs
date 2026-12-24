use super::*;
use crate::domain::{task_initials, Caller};
use voxie_contracts::contracts::flow::task::v2::types::{
    CreateTimeLogRequest, CreateTimeLogResponse, DeleteTimeLogResponse, GetTimeLogsResponse,
};
pub async fn list<const V2: bool>(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let (c, id) = activity::readable::<V2>(&s, &u, &raw).await?;
    let fail = |_| failure("Failed to get time logs");
    let mut time_logs = s.store.time_logs(id).await.map_err(fail)?;
    // Names come from the caller's business only, so someone who has left it stays unnamed.
    let people = s
        .store
        .contacts(c.business, time_logs.iter().map(|l| l.user_id))
        .await
        .map_err(fail)?;
    for log in &mut time_logs {
        let name = people
            .get(&log.user_id)
            .map(|(name, email)| if name.is_empty() { email } else { name })
            .map_or("", String::as_str);
        log.actor_name = name.into();
        log.actor_initials = task_initials(name);
    }
    Ok(json_response(
        StatusCode::OK,
        &GetTimeLogsResponse { time_logs },
    ))
}
pub async fn create(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateTimeLogRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("duration_minutes", f.duration_minutes);
    checks.required("description", &f.description);
    let task = checks.positive_path_id("task_id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s.store.task_writer(c, task, false).await.unwrap_or(false) {
        return Err(denied());
    }
    let time_log_id = s
        .store
        .add_log(
            c,
            task,
            f.duration_minutes.unwrap_or_default(),
            &f.description,
        )
        .await
        .map_err(|_| failure("Failed to create time log"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateTimeLogResponse {
            time_log_id,
            message: "Time log created successfully".into(),
        },
    ))
}
pub async fn delete(
    State(s): State<Arc<Workspaces>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let c = Caller::for_user(business(&s, &u).await?, &u);
    if !s
        .store
        .remove_log(c, id)
        .await
        .map_err(|_| failure("Failed to delete time log"))?
    {
        return Err(denied());
    }
    Ok(json_response(
        StatusCode::OK,
        &DeleteTimeLogResponse {
            message: "Time log deleted successfully".into(),
        },
    ))
}

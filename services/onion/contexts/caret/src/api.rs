use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::Serialize;
use serde_json::{Map, Value};
use voxie_contracts::contracts::hub::caret::v1::types::{
    BuddyRoutine as ContractBuddyRoutine, BuddyRun as ContractBuddyRun,
    BuddySettings as ContractBuddySettings, CaretToolDef, DeleteBuddyRoutineResponse,
    GetBuddySettingsResponse, GetBuddyThreadResponse, GetProviderStatusResponse,
    ListBuddyRoutinesResponse, ListBuddyRunsResponse, ListToolsResponse, PutBuddySettingsResponse,
    RateReplyResponse, SetBuddyRoutineEnabledResponse, StopReplyResponse,
};

use crate::application::{format_optional_stamp, CaretService, ToolDecisionOutcome};
use crate::domain::{BuddyAction, BuddyRoutine, BuddyRun, BuddySettings, CaretError, ToolDef};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<CaretService>) -> Router {
    Router::new()
        .route("/caret/tools", get(list_tools))
        .route("/ai/status", get(get_provider_status))
        .route("/caret/tools/decision", post(decide_tool))
        .route("/ai/generate-text-stream/stop", post(stop_reply))
        .route("/caret/feedback", post(rate_reply))
        .route(
            "/caret/buddy/settings",
            get(get_buddy_settings).put(put_buddy_settings),
        )
        .route("/caret/buddy/runs", get(list_buddy_runs))
        .route("/caret/buddy/actions", get(list_buddy_actions))
        .route("/caret/buddy/actions/decision", post(decide_buddy_action))
        .route("/caret/buddy/thread", get(get_buddy_thread))
        .route("/caret/buddy/routines", get(list_buddy_routines))
        .route(
            "/caret/buddy/routines/enabled",
            post(set_buddy_routine_enabled),
        )
        .route("/caret/buddy/routines/delete", post(delete_buddy_routine))
        .with_state(service)
}

fn error_response(error: CaretError) -> Response {
    match error {
        CaretError::PermissionDenied => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        CaretError::BadRequest(message) | CaretError::InvalidFeedback(message) => {
            onekit_error_response(StatusCode::BAD_REQUEST, &message)
        }
        CaretError::NotFound(message) => onekit_error_response(StatusCode::NOT_FOUND, &message),
        CaretError::Conflict(message) => onekit_error_response(StatusCode::CONFLICT, &message),
        CaretError::Internal(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
        }
    }
}

fn invalid_body() -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
}

async fn read_body(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_object(bytes: &[u8]) -> Result<Option<Map<String, Value>>, Response> {
    let blank = bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if blank {
        return Ok(None);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| invalid_body())?;
    match value {
        Value::Null => Ok(None),
        Value::Object(object) => Ok(Some(object)),
        _ => Err(invalid_body()),
    }
}

fn take_string(object: &mut Map<String, Value>, key: &str) -> Result<String, Response> {
    match object.remove(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value),
        Some(_) => Err(invalid_body()),
    }
}

fn take_i64(object: &mut Map<String, Value>, key: &str) -> Result<i64, Response> {
    match object.remove(key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => number.as_i64().ok_or_else(invalid_body),
        Some(_) => Err(invalid_body()),
    }
}

fn take_i32(object: &mut Map<String, Value>, key: &str) -> Result<i32, Response> {
    let value = take_i64(object, key)?;
    i32::try_from(value).map_err(|_| invalid_body())
}

fn take_bool(object: &mut Map<String, Value>, key: &str) -> Result<bool, Response> {
    match object.remove(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(value),
        Some(_) => Err(invalid_body()),
    }
}

fn tool_def_to_proto(tool: &ToolDef) -> CaretToolDef {
    CaretToolDef {
        name: tool.name.to_string(),
        description: tool.description.to_string(),
        module: tool.module.to_string(),
        scope: tool.scope.to_string(),
        requires_approval: tool.requires_approval,
        input_hint: tool.input_hint.to_string(),
        output_hint: tool.output_hint.to_string(),
        freshness: tool.freshness.to_string(),
        side_effect: tool.side_effect.to_string(),
        approval_reason: tool.approval_reason.to_string(),
    }
}

#[derive(Serialize)]
struct ToolDecisionJson {
    #[serde(skip_serializing_if = "String::is_empty")]
    tool_call_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
    #[serde(skip_serializing_if = "is_false")]
    executed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool: Option<CaretToolDef>,
    #[serde(skip_serializing_if = "String::is_empty")]
    preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<Value>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    duration_ms: i64,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_zero_i64_field(value: &i64) -> bool {
    *value == 0
}

fn tool_decision_json(outcome: ToolDecisionOutcome) -> ToolDecisionJson {
    ToolDecisionJson {
        tool_call_id: outcome.tool_call_id,
        status: outcome.status,
        message: outcome.message,
        executed: outcome.executed,
        tool: Some(tool_def_to_proto(&outcome.tool)),
        preview: outcome.preview,
        output: outcome.output,
        duration_ms: outcome.duration_ms,
    }
}

async fn list_tools(State(service): State<Arc<CaretService>>, request: Request) -> Response {
    let mode =
        onion_platform::http::first_query_value(request.uri().query(), "mode").unwrap_or_default();
    let tools = service
        .list_tools(&mode)
        .into_iter()
        .map(|tool| tool_def_to_proto(&tool))
        .collect();
    json_response(StatusCode::OK, &ListToolsResponse { tools })
}

async fn get_provider_status(State(service): State<Arc<CaretService>>) -> Response {
    let (available, primary_provider, providers) = service.provider_status();
    json_response(
        StatusCode::OK,
        &GetProviderStatusResponse {
            available,
            primary_provider,
            providers: Value::Object(providers),
        },
    )
}

async fn decide_tool(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let tool_call_id = match take_string(&mut object, "tool_call_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let name = match take_string(&mut object, "name") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let decision = match take_string(&mut object, "decision") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mode = match take_string(&mut object, "mode") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let session_id = match take_string(&mut object, "session_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let raw_input = object.remove("input").unwrap_or(Value::Null);
    let input = match raw_input {
        Value::Null => Map::new(),
        Value::Object(map) => map,
        _ => return onekit_error_response(StatusCode::BAD_REQUEST, "input must be a JSON object"),
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service
        .decide_tool(
            auth.as_ref(),
            &tool_call_id,
            &name,
            input,
            &decision,
            &mode,
            &session_id,
        )
        .await
    {
        Ok(outcome) => json_response(StatusCode::OK, &tool_decision_json(outcome)),
        Err(error) => error_response(error),
    }
}

async fn stop_reply(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let session_id = match take_string(&mut object, "session_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service.stop_reply(auth.as_ref(), &session_id).await {
        Ok(stopped) => json_response(StatusCode::OK, &StopReplyResponse { stopped }),
        Err(error) => error_response(error),
    }
}

async fn rate_reply(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let session_id = match take_string(&mut object, "session_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let message_id = match take_string(&mut object, "message_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let rating = match take_string(&mut object, "rating") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let reason = match take_string(&mut object, "reason") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service
        .rate_reply(auth.as_ref(), &session_id, &message_id, &rating, &reason)
        .await
    {
        Ok(saved) => json_response(StatusCode::OK, &RateReplyResponse { saved }),
        Err(error) => error_response(error),
    }
}

fn settings_to_proto(settings: &BuddySettings) -> ContractBuddySettings {
    ContractBuddySettings {
        enabled: settings.enabled,
        instructions: settings.instructions.clone(),
        interval_minutes: settings.interval_minutes as i32,
        daily_run_cap: settings.daily_run_cap as i32,
        run_as_user_id: settings.run_as_user_id,
    }
}

fn routine_to_proto(routine: &BuddyRoutine) -> ContractBuddyRoutine {
    ContractBuddyRoutine {
        id: routine.id,
        name: routine.name.clone(),
        instructions: routine.instructions.clone(),
        every_minutes: routine.every_minutes as i32,
        enabled: routine.enabled,
        next_run_at: format_optional_stamp(&routine.next_run_at),
        last_run_at: format_optional_stamp(&routine.last_run_at),
    }
}

fn run_to_proto(run: &BuddyRun) -> ContractBuddyRun {
    ContractBuddyRun {
        id: run.id,
        trigger_kind: run.trigger_kind.clone(),
        status: run.status.clone(),
        report: run.report.clone(),
        error: run.error.clone(),
        tool_calls: run.tool_calls,
        tokens: run.tokens,
        created_at: format_optional_stamp(&run.created_at),
        started_at: format_optional_stamp(&run.started_at),
        finished_at: format_optional_stamp(&run.finished_at),
    }
}

#[derive(Serialize)]
struct BuddyActionJson {
    #[serde(skip_serializing_if = "is_zero_i64")]
    id: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    run_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    tool_name: String,
    input: Value,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "is_zero_i64_field")]
    decided_by: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "String::is_empty")]
    expires_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    decided_at: String,
}

impl From<BuddyAction> for BuddyActionJson {
    fn from(action: BuddyAction) -> Self {
        Self {
            id: action.id,
            run_id: action.run_id,
            tool_name: action.tool_name,
            input: action.input,
            status: action.status,
            decided_by: action.decided_by,
            result: action.result,
            expires_at: format_optional_stamp(&action.expires_at),
            created_at: format_optional_stamp(&action.created_at),
            decided_at: format_optional_stamp(&action.decided_at),
        }
    }
}

#[derive(Serialize)]
struct ListBuddyActionsJson {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    actions: Vec<BuddyActionJson>,
}

#[derive(Serialize)]
struct DecideBuddyActionJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<BuddyActionJson>,
}

async fn get_buddy_settings(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let auth = auth_user.map(|Extension(user)| user);
    match service.get_buddy_settings(auth.as_ref()).await {
        Ok(settings) => json_response(
            StatusCode::OK,
            &GetBuddySettingsResponse {
                settings: Some(Box::new(settings_to_proto(&settings))),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn put_buddy_settings(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let enabled = match take_bool(&mut object, "enabled") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let instructions = match take_string(&mut object, "instructions") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let interval_minutes = match take_i32(&mut object, "interval_minutes") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let daily_run_cap = match take_i32(&mut object, "daily_run_cap") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service
        .put_buddy_settings(
            auth.as_ref(),
            enabled,
            &instructions,
            i64::from(interval_minutes),
            i64::from(daily_run_cap),
        )
        .await
    {
        Ok(settings) => json_response(
            StatusCode::OK,
            &PutBuddySettingsResponse {
                settings: Some(Box::new(settings_to_proto(&settings))),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn list_buddy_runs(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let auth = auth_user.map(|Extension(user)| user);
    match service.list_buddy_runs(auth.as_ref()).await {
        Ok(runs) => json_response(
            StatusCode::OK,
            &ListBuddyRunsResponse {
                runs: runs.iter().map(run_to_proto).collect(),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn list_buddy_actions(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let status = onion_platform::http::first_query_value(request.uri().query(), "status")
        .unwrap_or_default();
    let auth = auth_user.map(|Extension(user)| user);
    match service.list_buddy_actions(auth.as_ref(), &status).await {
        Ok(actions) => json_response(
            StatusCode::OK,
            &ListBuddyActionsJson {
                actions: actions.into_iter().map(BuddyActionJson::from).collect(),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn decide_buddy_action(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let action_id = match take_i64(&mut object, "action_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let decision = match take_string(&mut object, "decision") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service
        .decide_buddy_action(auth.as_ref(), action_id, &decision)
        .await
    {
        Ok(action) => json_response(
            StatusCode::OK,
            &DecideBuddyActionJson {
                action: Some(BuddyActionJson::from(action)),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn get_buddy_thread(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let auth = auth_user.map(|Extension(user)| user);
    match service.get_buddy_thread(auth.as_ref()).await {
        Ok(thread) => json_response(
            StatusCode::OK,
            &GetBuddyThreadResponse {
                session_id: thread.session_id,
                last_post_at: format_optional_stamp(&thread.last_post_at),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn list_buddy_routines(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let auth = auth_user.map(|Extension(user)| user);
    match service.list_buddy_routines(auth.as_ref()).await {
        Ok(routines) => json_response(
            StatusCode::OK,
            &ListBuddyRoutinesResponse {
                routines: routines.iter().map(routine_to_proto).collect(),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn set_buddy_routine_enabled(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let id = match take_i64(&mut object, "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let enabled = match take_bool(&mut object, "enabled") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service
        .set_buddy_routine_enabled(auth.as_ref(), id, enabled)
        .await
    {
        Ok(routine) => json_response(
            StatusCode::OK,
            &SetBuddyRoutineEnabledResponse {
                routine: Some(Box::new(routine_to_proto(&routine))),
            },
        ),
        Err(error) => error_response(error),
    }
}

async fn delete_buddy_routine(
    State(service): State<Arc<CaretService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut object = match decode_object(&bytes) {
        Ok(Some(object)) => object,
        Ok(None) => Map::new(),
        Err(response) => return response,
    };
    let id = match take_i64(&mut object, "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let auth = auth_user.map(|Extension(user)| user);
    match service.delete_buddy_routine(auth.as_ref(), id).await {
        Ok(()) => json_response(StatusCode::OK, &DeleteBuddyRoutineResponse {}),
        Err(error) => error_response(error),
    }
}

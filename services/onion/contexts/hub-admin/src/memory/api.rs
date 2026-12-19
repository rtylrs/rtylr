use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{contract_body, json_response, parse_query_i32};
use voxie_contracts::contracts::hub::memory::v1::types as memory;

use crate::memory::domain::{ChatMessage, ChatSession, MemoryError, Project, UserMemory};
use crate::memory::service::{
    chat_title, memory_origin_of, message_attachments_json, message_content_and_blocks,
    message_response_ms_of, session_archived, session_pinned, session_project_id, MemoryService,
};
use crate::util::{error, fmt_ts_zero, permission_denied};

pub fn router(service: Arc<MemoryService>) -> Router {
    Router::new()
        .route("/hub/memory/v1/chats", get(list_chats))
        .route(
            "/hub/memory/v1/chats/{session_id}",
            put(rename_chat).delete(delete_chat),
        )
        .route(
            "/hub/memory/v1/chats/{session_id}/messages",
            get(get_chat_messages),
        )
        .route("/hub/memory/v1/chats/{session_id}/pin", put(pin_chat))
        .route(
            "/hub/memory/v1/chats/{session_id}/project",
            put(set_chat_project),
        )
        .route(
            "/hub/memory/v1/chat-projects",
            get(list_projects).post(save_project),
        )
        .route(
            "/hub/memory/v1/chat-projects/{id}",
            axum::routing::delete(archive_project),
        )
        .route(
            "/hub/memory/v1/caret-memories",
            get(list_memories).post(save_memory),
        )
        .route(
            "/hub/memory/v1/caret-memories/{id}",
            axum::routing::delete(delete_memory),
        )
        .with_state(service)
}

fn has_business_identity(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| user.user_id > 0 && user.business_id > 0)
}

fn chat_summary_payload(session: ChatSession) -> memory::ChatSummary {
    let title = chat_title(&session);
    memory::ChatSummary {
        id: session.session_id.clone(),
        title,
        summary: session.summary.clone(),
        updated_at: fmt_ts_zero(session.updated_at),
        pinned: session_pinned(&session),
        archived: session_archived(&session),
        project_id: session_project_id(&session),
    }
}

fn chat_message_payload(message: ChatMessage) -> memory::ChatMessage {
    let (content, blocks_json) = message_content_and_blocks(&message);
    memory::ChatMessage {
        id: message.id.to_string(),
        role: message.role.clone(),
        content,
        created_at: fmt_ts_zero(message.created_at),
        tokens_used: message.tokens_used,
        attachments_json: message_attachments_json(&message),
        blocks_json,
        response_ms: message_response_ms_of(&message),
    }
}

fn project_payload(project: Project) -> memory::CaretProject {
    memory::CaretProject {
        id: project.id,
        name: project.name,
        icon: project.icon,
        color: project.color,
        context: project.context,
        updated_at: fmt_ts_zero(project.updated_at),
    }
}

fn memory_payload(memory: UserMemory) -> memory::CaretMemory {
    let origin = memory_origin_of(&memory);
    memory::CaretMemory {
        id: memory.id.to_string(),
        r#type: memory.memory_type,
        value: memory.value,
        created_at: fmt_ts_zero(memory.created_at),
        updated_at: fmt_ts_zero(memory.updated_at),
        origin,
    }
}

async fn list_chats(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value as i64,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    let limit = if limit <= 0 {
        20
    } else if limit > 100 {
        100
    } else {
        limit
    };
    let offset = offset.max(0);
    let sessions = match service
        .list_user_sessions(user.user_id, user.business_id, limit, offset)
        .await
    {
        Ok(sessions) => sessions,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list chat sessions",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &memory::ListChatsResponse {
            chats: sessions.into_iter().map(chat_summary_payload).collect(),
        },
    )
}

async fn get_chat_messages(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(session_id): Path<String>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if session_id.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Session ID is required");
    }
    let messages = match service
        .session_messages(&session_id, user.user_id, user.business_id)
        .await
    {
        Ok(messages) => messages,
        Err(MemoryError::ChatNotFound) => {
            return error(StatusCode::NOT_FOUND, "Chat session not found")
        }
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get chat messages",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &memory::GetChatMessagesResponse {
            messages: messages.into_iter().map(chat_message_payload).collect(),
        },
    )
}

async fn delete_chat(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(session_id): Path<String>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    match service
        .delete_session(&session_id, user.user_id, user.business_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &memory::DeleteChatResponse { deleted: true },
        ),
        Err(MemoryError::ChatNotFound) => error(StatusCode::NOT_FOUND, "Chat session not found"),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete chat session",
        ),
    }
}

async fn rename_chat(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(session_id): Path<String>,
    request: Request,
) -> Response {
    let req: memory::RenameChatRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if req.title.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Title is required");
    }
    if req.title.len() > 120 {
        return error(StatusCode::BAD_REQUEST, "Title is too long");
    }
    match service
        .rename_session(&session_id, user.user_id, user.business_id, &req.title)
        .await
    {
        Ok(_) => json_response(
            StatusCode::OK,
            &memory::RenameChatResponse { updated: true },
        ),
        Err(MemoryError::ChatNotFound) => error(StatusCode::NOT_FOUND, "Chat session not found"),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to rename chat session",
        ),
    }
}

async fn pin_chat(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(session_id): Path<String>,
    request: Request,
) -> Response {
    let req: memory::PinChatRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    match service
        .set_session_pinned(&session_id, user.user_id, user.business_id, req.pinned)
        .await
    {
        Ok(_) => json_response(StatusCode::OK, &memory::PinChatResponse { updated: true }),
        Err(MemoryError::ChatNotFound) => error(StatusCode::NOT_FOUND, "Chat session not found"),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update chat session",
        ),
    }
}

async fn list_projects(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let projects = match service.list_projects(user.user_id, user.business_id).await {
        Ok(projects) => projects,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list projects"),
    };
    json_response(
        StatusCode::OK,
        &memory::ListProjectsResponse {
            projects: projects.into_iter().map(project_payload).collect(),
        },
    )
}

async fn save_project(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: memory::SaveProjectRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let project = match service
        .save_project(
            Project {
                id: req.id,
                name: req.name,
                icon: req.icon,
                color: req.color,
                context: req.context,
                updated_at: None,
            },
            user.user_id,
            user.business_id,
        )
        .await
    {
        Ok(project) => project,
        Err(_) => return error(StatusCode::BAD_REQUEST, "Invalid project"),
    };
    json_response(
        StatusCode::OK,
        &memory::SaveProjectResponse {
            project: Some(Box::new(project_payload(project))),
        },
    )
}

async fn archive_project(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(id): Path<String>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    match service
        .archive_project(&id, user.user_id, user.business_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &memory::ArchiveProjectResponse { archived: true },
        ),
        Err(MemoryError::ChatNotFound) => error(StatusCode::NOT_FOUND, "Project not found"),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to archive project",
        ),
    }
}

async fn set_chat_project(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(session_id): Path<String>,
    request: Request,
) -> Response {
    let req: memory::SetChatProjectRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    match service
        .set_chat_project(&session_id, user.user_id, user.business_id, &req.project_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &memory::SetChatProjectResponse { updated: true },
        ),
        Err(MemoryError::ChatNotFound) => error(StatusCode::NOT_FOUND, "Chat or project not found"),
        Err(_) => error(StatusCode::BAD_REQUEST, "Could not assign chat to project"),
    }
}

async fn list_memories(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let memories = match service.list_memories(user.user_id, user.business_id).await {
        Ok(memories) => memories,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load memories"),
    };
    json_response(
        StatusCode::OK,
        &memory::ListMemoriesResponse {
            memories: memories.into_iter().map(memory_payload).collect(),
        },
    )
}

async fn save_memory(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: memory::SaveMemoryRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let raw_id = req.id.trim();
    let id = if raw_id.is_empty() {
        0
    } else {
        match raw_id.parse::<i64>() {
            Ok(parsed) if parsed > 0 => parsed,
            _ => return error(StatusCode::BAD_REQUEST, "Invalid memory"),
        }
    };
    let saved = match service
        .save_memory(id, &req.value, user.user_id, user.business_id)
        .await
    {
        Ok(memory) => memory,
        Err(MemoryError::InvalidMemory) => {
            return error(
                StatusCode::BAD_REQUEST,
                "Memory must be 1 to 500 characters",
            )
        }
        Err(MemoryError::MemoryNotFound) => {
            return error(StatusCode::NOT_FOUND, "Memory not found")
        }
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to save memory"),
    };
    json_response(
        StatusCode::OK,
        &memory::SaveMemoryResponse {
            memory: Some(Box::new(memory_payload(saved))),
        },
    )
}

async fn delete_memory(
    State(service): State<Arc<MemoryService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(id): Path<String>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_business_identity(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let id = match id.trim().parse::<i64>() {
        Ok(parsed) if parsed > 0 => parsed,
        _ => return error(StatusCode::BAD_REQUEST, "Invalid memory"),
    };
    match service
        .delete_memory(id, user.user_id, user.business_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &memory::DeleteMemoryResponse { deleted: true },
        ),
        Err(MemoryError::MemoryNotFound) => error(StatusCode::NOT_FOUND, "Memory not found"),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete memory"),
    }
}

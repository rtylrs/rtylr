use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
};
use voxie_contracts::contracts::support::tickets::v1::types::{
    CreateTicketRequest, CreateTicketResponse, GetTicketResponse, ListTicketsResponse,
    Ticket as ContractTicket, TicketMessage, UpdateTicketRequest, UpdateTicketResponse,
};

use crate::application::SupportTicketsService;
use crate::domain::{
    MessageInput, Ticket as DomainTicket, TicketError, TicketInput, TicketUpdateInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SupportTicketsService>) -> Router {
    Router::new()
        .route(
            "/support/tickets",
            get(list_tickets).post(create_ticket).put(update_ticket),
        )
        .route("/support/tickets/detail", get(get_ticket))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => format_rfc3339_nano(time.and_utc()),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn ticket_payload(ticket: DomainTicket) -> ContractTicket {
    ContractTicket {
        id: ticket.id,
        business_id: ticket.business_id,
        customer_name: ticket.customer_name,
        customer_email: ticket.customer_email,
        subject: ticket.subject,
        status: ticket.status,
        priority: ticket.priority,
        assigned_to: ticket.assigned_to,
        channel: ticket.channel,
        created_at: format_time(ticket.created_at),
        updated_at: format_time(ticket.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn list_tickets(
    State(service): State<Arc<SupportTicketsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let status = first_query_value(raw_query.as_deref(), "status").unwrap_or_default();
    let mut page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 20;
    }
    let (items, total) = match service
        .list(auth_user.business_id, &status, page, page_size)
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list support tickets",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTicketsResponse {
            tickets: items.into_iter().map(ticket_payload).collect(),
            total: total as i32,
            page,
            page_size,
        },
    )
}

async fn get_ticket(
    State(service): State<Arc<SupportTicketsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let id = match parse_query_i64(raw_query.as_deref(), "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let ticket = match service.get_by_id(auth_user.business_id, id).await {
        Ok(ticket) => ticket,
        Err(TicketError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Support ticket not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get support ticket",
            )
        }
    };
    let messages = match service.list_messages(auth_user.business_id, id).await {
        Ok(messages) => messages,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list ticket messages",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetTicketResponse {
            ticket: Some(Box::new(ticket_payload(ticket))),
            messages: messages
                .into_iter()
                .map(|message| TicketMessage {
                    id: message.id,
                    ticket_id: message.ticket_id,
                    sender_type: message.sender_type,
                    sender_name: message.sender_name,
                    body: message.body,
                    is_internal: message.is_internal,
                    created_at: format_time(message.created_at),
                })
                .collect(),
        },
    )
}

async fn create_ticket(
    State(service): State<Arc<SupportTicketsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTicketRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.subject.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Subject is required");
    }
    if req.customer_email.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Customer email is required");
    }
    let ticket_id = match service
        .create(&TicketInput {
            business_id: auth_user.business_id,
            customer_name: req.customer_name.clone(),
            customer_email: req.customer_email.clone(),
            subject: req.subject.clone(),
            status: String::new(),
            priority: req.priority,
            assigned_to: req.assigned_to,
            channel: req.channel,
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create support ticket",
            )
        }
    };
    if !req.body.is_empty() {
        let sender_name = if req.sender_name.is_empty() {
            req.customer_name.clone()
        } else {
            req.sender_name.clone()
        };
        let _ = service
            .create_message(&MessageInput {
                ticket_id,
                sender_type: "customer".to_string(),
                sender_name,
                body: req.body,
                is_internal: false,
            })
            .await;
    }
    json_response(
        StatusCode::OK,
        &CreateTicketResponse {
            ticket_id,
            message: "Support ticket created".to_string(),
        },
    )
}

async fn update_ticket(
    State(service): State<Arc<SupportTicketsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateTicketRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if service
        .update(&TicketUpdateInput {
            business_id: auth_user.business_id,
            id: req.id,
            subject: req.subject,
            status: req.status,
            priority: req.priority,
            assigned_to: req.assigned_to,
            channel: req.channel,
        })
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update support ticket",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateTicketResponse {
            message: "Support ticket updated".to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::SqlxTicketRepository;
    use onion_platform::authorization::EffectiveAccess;

    #[tokio::test]
    async fn only_business_admins_can_read_customer_details() {
        // Nothing listens here, so a request that gets past the access check fails with a 500.
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(200))
            .connect_lazy("mysql://root@127.0.0.1:1/none")
            .unwrap();
        let service = Arc::new(SupportTicketsService::new(Arc::new(
            SqlxTicketRepository::new(pool),
        )));
        for (is_admin, expected) in [
            (false, StatusCode::FORBIDDEN),
            (true, StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            let user = AuthUser {
                user_id: 1,
                business_id: 1,
                effective_access: Some(EffectiveAccess {
                    is_admin,
                    ..Default::default()
                }),
                ..Default::default()
            };
            for response in [
                list_tickets(
                    State(service.clone()),
                    Extension(user.clone()),
                    RawQuery(None),
                )
                .await,
                get_ticket(
                    State(service.clone()),
                    Extension(user.clone()),
                    RawQuery(Some("id=1".to_string())),
                )
                .await,
            ] {
                assert_eq!(response.status(), expected);
            }
        }
    }
}

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use onion_platform::http::{contract_body, json_response};
use voxie_contracts::contracts::hub::caret::v1::types as dto;

use crate::application::CaretService;

pub fn router(service: Arc<CaretService>) -> Router {
    Router::new()
        .route("/hub/caret/v1/tools", post(list_caret_tools))
        .with_state(service)
}

async fn list_caret_tools(State(service): State<Arc<CaretService>>, request: Request) -> Response {
    let req: dto::ListCaretToolsRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let tools = service
        .list_tools(&req.mode)
        .into_iter()
        .map(|tool| dto::CaretTool {
            name: tool.name.to_string(),
            label: tool.name.to_string(),
            description: tool.description.to_string(),
            category: tool.module.to_string(),
            requires_approval: tool.requires_approval,
            scope: tool.scope.to_string(),
        })
        .collect();
    json_response(StatusCode::OK, &dto::ListCaretToolsResponse { tools })
}

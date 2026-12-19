use std::sync::Arc;

use axum::Router;

use crate::application::EmailTestService;

pub fn router(_service: Arc<EmailTestService>) -> Router {
    Router::new()
}

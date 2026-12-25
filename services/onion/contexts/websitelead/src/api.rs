use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::website::lead::v1::types::{
    AnalyticsEventRequest, AnalyticsEventResponse, ContactRequest, ContactResponse,
    NewsletterRequest, NewsletterResponse, SubmitQuoteRequest, SubmitQuoteResponse,
};

use crate::application::WebsiteLeadService;
use crate::crm::usable_email;
use crate::domain::{
    is_allowed_language, is_allowed_newsletter_source, LeadInput, SubscriberInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(service: Arc<WebsiteLeadService>) -> Router {
    Router::new()
        .route("/quote", post(submit_quote))
        .route("/contact", post(contact))
        .route("/newsletter", post(subscribe_newsletter))
        .route("/analytics/event", post(record_analytics_event))
        .layer(axum::middleware::from_fn_with_state(
            Arc::new(onion_platform::rate_limit::contract_meta_rate_limits()),
            onion_platform::rate_limit::meta_rate_limit_middleware,
        ))
        .with_state(service)
}

async fn read_json_body<T: serde::de::DeserializeOwned + Default>(
    request: Request,
) -> Result<T, Response> {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return Err(onekit_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request body too large",
            ))
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let Some(start) = trimmed else {
        return Ok(T::default());
    };
    let candidate = &bytes[start..];
    if candidate == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(&bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn validate_quote(req: &SubmitQuoteRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    let name_len = req.name.chars().count();
    if !(1..=200).contains(&name_len) {
        violations.push("name must be between 1 and 200 characters".to_string());
    }
    if req.email.chars().count() > 255 {
        violations.push("email must be between 0 and 255 characters".to_string());
    }
    if req.phone_number.chars().count() > 50 {
        violations.push("phone_number must be between 0 and 50 characters".to_string());
    }
    if req.company.chars().count() > 200 {
        violations.push("company must be between 0 and 200 characters".to_string());
    }
    if req.service.is_empty() {
        violations.push("service is required".to_string());
    }
    let service_len = req.service.chars().count();
    if !(1..=200).contains(&service_len) {
        violations.push("service must be between 1 and 200 characters".to_string());
    }
    if req.project.chars().count() > 5000 {
        violations.push("project must be between 0 and 5000 characters".to_string());
    }
    if req.budget.chars().count() > 200 {
        violations.push("budget must be between 0 and 200 characters".to_string());
    }
    if req.timeline.chars().count() > 200 {
        violations.push("timeline must be between 0 and 200 characters".to_string());
    }
    if req.source.chars().count() > 200 {
        violations.push("source must be between 0 and 200 characters".to_string());
    }
    violations
}

fn validate_contact(req: &ContactRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    let name_len = req.name.chars().count();
    if !(1..=200).contains(&name_len) {
        violations.push("name must be between 1 and 200 characters".to_string());
    }
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    }
    let email_len = req.email.chars().count();
    if !(3..=255).contains(&email_len) {
        violations.push("email must be between 3 and 255 characters".to_string());
    }
    if req.phone_number.chars().count() > 50 {
        violations.push("phone_number must be between 0 and 50 characters".to_string());
    }
    if req.message.chars().count() > 5000 {
        violations.push("message must be between 0 and 5000 characters".to_string());
    }
    violations
}

fn validate_newsletter(req: &NewsletterRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    }
    let email_len = req.email.chars().count();
    if !(3..=255).contains(&email_len) {
        violations.push("email must be between 3 and 255 characters".to_string());
    }
    if req.source.chars().count() > 100 {
        violations.push("source must be between 0 and 100 characters".to_string());
    }
    if req.post_slug.chars().count() > 255 {
        violations.push("post_slug must be between 0 and 255 characters".to_string());
    }
    if req.post_title.chars().count() > 255 {
        violations.push("post_title must be between 0 and 255 characters".to_string());
    }
    if req.post_category.chars().count() > 100 {
        violations.push("post_category must be between 0 and 100 characters".to_string());
    }
    if req.language.chars().count() > 10 {
        violations.push("language must be between 0 and 10 characters".to_string());
    }
    violations
}

fn validate_analytics(req: &AnalyticsEventRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.event.chars().count() > 100 {
        violations.push("event must be between 0 and 100 characters".to_string());
    }
    if req.page.chars().count() > 500 {
        violations.push("page must be between 0 and 500 characters".to_string());
    }
    if req.job_title.chars().count() > 500 {
        violations.push("job_title must be between 0 and 500 characters".to_string());
    }
    violations
}

fn fail_validation(violations: Vec<String>) -> Response {
    validation_error_response(violations)
}

pub(crate) fn simple_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if local.chars().any(char::is_whitespace) || domain.chars().any(char::is_whitespace) {
        return false;
    }
    if local.contains('@') || domain.contains('@') {
        return false;
    }
    domain.contains('.')
}

/// The browser sends one UUID per filled form, so a resend of the same form is
/// recognised even after the shared idempotency cache has forgotten it.
fn submission_key(headers: &HeaderMap) -> Option<String> {
    let value = headers
        .get(onion_platform::idempotency::IDEMPOTENCY_HEADER)?
        .to_str()
        .ok()?
        .trim();
    let uuid = value.len() == 36
        && value.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    uuid.then(|| value.to_ascii_lowercase())
}

async fn submit_quote(
    State(service): State<Arc<WebsiteLeadService>>,
    request: Request,
) -> Response {
    let key = submission_key(request.headers());
    let mut req: SubmitQuoteRequest = match read_json_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_quote(&req);
    if !violations.is_empty() {
        return fail_validation(violations);
    }

    req.email = req.email.trim().to_string();
    req.phone_number = req.phone_number.trim().to_string();
    let digits = req
        .phone_number
        .chars()
        .filter(|character| character.is_ascii_digit())
        .count();
    if req.email.is_empty() && req.phone_number.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "email or phone number is required");
    }
    if !req.email.is_empty() && !simple_email(&req.email) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "email is invalid");
    }
    if !req.phone_number.is_empty() && digits < 7 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "phone number is invalid");
    }

    let project = if req.timeline.is_empty() {
        req.project.clone()
    } else {
        format!("Timeline: {}\n\n{}", req.timeline, req.project.trim())
    };

    let input = LeadInput {
        name: req.name.clone(),
        email: req.email.clone(),
        phone: req.phone_number.clone(),
        company: req.company.clone(),
        service: req.service.clone(),
        project,
        budget: req.budget.clone(),
        source: req.source.clone(),
    };

    match service.submit(input, key.as_deref()).await {
        Ok(id) => json_response(
            StatusCode::OK,
            &SubmitQuoteResponse {
                id,
                message: "Quote request received".to_string(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to submit quote request",
        ),
    }
}

async fn contact(State(service): State<Arc<WebsiteLeadService>>, request: Request) -> Response {
    let key = submission_key(request.headers());
    let req: ContactRequest = match read_json_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_contact(&req);
    if !violations.is_empty() {
        return fail_validation(violations);
    }

    match service
        .submit(
            LeadInput {
                name: req.name,
                email: req.email,
                phone: req.phone_number,
                company: String::new(),
                service: "contact".to_string(),
                project: req.message,
                budget: String::new(),
                source: String::new(),
            },
            key.as_deref(),
        )
        .await
    {
        Ok(_) => json_response(
            StatusCode::OK,
            &ContactResponse {
                message: "Message received".to_string(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to submit contact request",
        ),
    }
}

async fn subscribe_newsletter(
    State(service): State<Arc<WebsiteLeadService>>,
    request: Request,
) -> Response {
    let mut req: NewsletterRequest = match read_json_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_newsletter(&req);
    if !violations.is_empty() {
        return fail_validation(violations);
    }

    req.email = req.email.trim().to_lowercase();
    req.source = req.source.trim().to_string();
    req.language = req.language.trim().to_string();
    if req.language.is_empty() {
        req.language = "en".to_string();
    }

    if req.email.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "email is required");
    }
    if req.email.chars().count() > 255 || usable_email(&req.email).is_none() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "email is invalid");
    }
    if req.source.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "source is required");
    }
    if !is_allowed_newsletter_source(&req.source) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "source is invalid");
    }
    if !is_allowed_language(&req.language) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "language is invalid");
    }

    match service
        .subscribe(SubscriberInput {
            email: req.email,
            source: req.source,
            post_slug: req.post_slug,
            post_title: req.post_title,
            post_category: req.post_category,
            language: req.language,
        })
        .await
    {
        Ok(id) => json_response(
            StatusCode::OK,
            &NewsletterResponse {
                id,
                message: "Subscribed".to_string(),
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to subscribe"),
    }
}

async fn record_analytics_event(request: Request) -> Response {
    let req: AnalyticsEventRequest = match read_json_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_analytics(&req);
    if !violations.is_empty() {
        return fail_validation(violations);
    }
    eprintln!(
        "website analytics event event={} page={} job_id={} job_title={}",
        req.event, req.page, req.job_id, req.job_title
    );
    json_response(StatusCode::OK, &AnalyticsEventResponse { logged: true })
}

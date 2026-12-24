use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{contract_body, json_response, validation_error_response};
use voxie_contracts::contracts::hub::business::v1::types as business;
use voxie_contracts::contracts::hub::config::v1::types as config;

use crate::config::domain::{ConfigInput, ConfigRecord, CustomDomain, DomainError};
use crate::config::industries::industry_groups;
use crate::config::service::ConfigService;
use crate::util::{error, fmt_ts_zero, permission_denied};

pub fn router(service: Arc<ConfigService>) -> Router {
    Router::new()
        .route(
            "/hub/config/v1/config",
            get(get_config).post(create_config).put(update_config),
        )
        .route(
            "/hub/config/v1/config/custom-domain",
            get(get_custom_domain)
                .post(register_custom_domain)
                .delete(remove_custom_domain),
        )
        .route(
            "/hub/config/v1/config/custom-domain/verify",
            post(verify_custom_domain),
        )
        .route("/hub/config/v1/config/test-email", post(send_test_email))
        .route("/hub/config/v1/industries", get(get_industries))
        .with_state(service)
}

fn config_payload(record: &ConfigRecord) -> config::ConfigPayload {
    config::ConfigPayload {
        owner_id: record.owner_id.clone(),
        site_name: record.site_name.clone(),
        logo_url: record.logo_url.clone(),
        favicon_url: record.favicon_url.clone(),
        meta_tags: record.meta_tags.clone(),
        contact_email: record.contact_email.clone(),
        contact_number: record.contact_number.clone(),
        sender_email: record.sender_email.clone(),
        email_provider: record.email_provider.clone(),
        sender_name: record.sender_name.clone(),
        reply_to_email: record.reply_to_email.clone(),
        email_notifications_enabled: record.email_notifications_enabled,
        smtp_host: record.smtp_host.clone(),
        smtp_port: record.smtp_port,
        smtp_username: record.smtp_username.clone(),
        smtp_password_configured: record.smtp_password_configured,
        website: record.website.clone(),
        maps_url: record.maps_url.clone(),
        address: record.address.clone(),
        city: record.city.clone(),
        zipcode: record.zipcode.clone(),
        country: record.country.clone(),
        instagram: record.instagram.clone(),
        maintenance_mode: record.maintenance_mode,
        maintenance_notice: record.maintenance_notice.clone(),
        addons_enabled: record.addons_enabled,
        enable_reviews: record.enable_reviews,
        enable_wishlist: record.enable_wishlist,
        enable_newsletter_signup: record.enable_newsletter_signup,
        about_content: record.about_content.clone(),
        footer_sub_text: record.footer_sub_text.clone(),
        slug: record.business_slug.clone(),
    }
}

fn custom_domain_payload(item: &CustomDomain, include_token: bool) -> config::CustomDomain {
    config::CustomDomain {
        id: item.id,
        business_id: item.business_id,
        domain: item.domain.clone(),
        status: item.status.clone(),
        verification_token: if include_token {
            item.verification_token.clone()
        } else {
            String::new()
        },
        ssl_status: item.ssl_status.clone(),
        verified_at: item
            .verified_at
            .map(crate::util::fmt_ts)
            .unwrap_or_default(),
        created_at: fmt_ts_zero(item.created_at),
        updated_at: fmt_ts_zero(item.updated_at),
    }
}

async fn resolve_business(service: &ConfigService, user: &AuthUser) -> Result<i64, Response> {
    service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn admin_business(
    service: &ConfigService,
    auth_user: Option<&Extension<AuthUser>>,
) -> Result<(AuthUser, i64), Response> {
    let Some(Extension(user)) = auth_user else {
        return Err(permission_denied());
    };
    if !user.is_business_admin() {
        return Err(permission_denied());
    }
    let business_id = resolve_business(service, user).await?;
    Ok((user.clone(), business_id))
}

async fn get_config(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let record = match service.get_config(business_id).await {
        Ok(record) => record,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get config"),
    };
    let business = business::Business {
        id: business_id,
        name: record.site_name.clone(),
        logo_url: record.logo_url.clone(),
        address: record.address.clone(),
        phone: record.contact_number.clone(),
        email: record.contact_email.clone(),
        website: record.website.clone(),
        country: record.country.clone(),
        slug: record.business_slug.clone(),
        account_name: record.business_name.clone(),
        ..Default::default()
    };
    json_response(
        StatusCode::OK,
        &config::GetConfigResponse {
            business: Some(Box::new(business)),
            maintenance: record.maintenance_mode,
        },
    )
}

async fn create_config(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: config::CreateConfigRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.key.is_empty() {
        violations.push("key is required".to_string());
    }
    if req.value.is_empty() {
        violations.push("value is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if !user.is_business_admin() {
        return permission_denied();
    }
    if req.key.is_empty() || req.value.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Key and value are required");
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = ConfigInput {
        owner_id: business_id.to_string(),
        business_id,
        site_name: req.key.clone(),
        contact_email: req.value.clone(),
        email_provider: "resend".into(),
        ..Default::default()
    };
    if service.create_config(input).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create config");
    }
    json_response(
        StatusCode::OK,
        &config::CreateConfigResponse {
            config_id: 0,
            message: "Config created successfully".into(),
        },
    )
}

async fn update_config(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: config::UpdateConfigRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if !user.is_business_admin() {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let current = match service.get_config(business_id).await {
        Ok(current) => current,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load current config",
            )
        }
    };
    let mut input = ConfigInput::from_record(&current);
    input.owner_id = business_id.to_string();
    input.business_id = business_id;
    if let Some(value) = &req.site_name {
        input.site_name = value.clone();
    }
    if let Some(value) = &req.logo_url {
        input.logo_url = value.clone();
    }
    if let Some(value) = &req.favicon_url {
        input.favicon_url = value.clone();
    }
    if let Some(value) = &req.contact_email {
        input.contact_email = value.clone();
    }
    if let Some(value) = &req.contact_number {
        input.contact_number = value.clone();
    }
    if let Some(value) = &req.sender_email {
        input.sender_email = value.clone();
    }
    if let Some(value) = &req.email_provider {
        input.email_provider = value.trim().to_string();
        if input.email_provider != "resend" && input.email_provider != "smtp" {
            return error(
                StatusCode::BAD_REQUEST,
                "email_provider must be resend or smtp",
            );
        }
    }
    if input.email_provider.is_empty() {
        input.email_provider = "resend".into();
    }
    if let Some(value) = &req.sender_name {
        input.sender_name = value.trim().to_string();
    }
    if let Some(value) = &req.reply_to_email {
        input.reply_to_email = value.trim().to_string();
    }
    if let Some(value) = req.email_notifications_enabled {
        input.email_notifications_enabled = value;
    }
    if let Some(value) = &req.smtp_host {
        input.smtp_host = value.trim().to_string();
    }
    if let Some(value) = req.smtp_port {
        if value <= 0 || value > 65535 {
            return error(
                StatusCode::BAD_REQUEST,
                "smtp_port must be between 1 and 65535",
            );
        }
        input.smtp_port = value;
    }
    if let Some(value) = &req.smtp_username {
        input.smtp_username = value.trim().to_string();
    }
    if let Some(value) = &req.smtp_password {
        input.smtp_password = value.clone();
    }
    if let Some(value) = &req.website {
        input.website = value.clone();
    }
    if let Some(value) = &req.maps_url {
        input.maps_url = value.clone();
    }
    if let Some(value) = &req.address {
        input.address = value.clone();
    }
    if let Some(value) = &req.city {
        input.city = value.clone();
    }
    if let Some(value) = &req.zipcode {
        input.zipcode = value.clone();
    }
    if let Some(value) = &req.country {
        input.country = value.clone();
    }
    if let Some(value) = &req.instagram {
        input.instagram = value.clone();
    }
    if let Some(value) = req.maintenance_mode {
        input.maintenance_mode = value;
    }
    if let Some(value) = &req.maintenance_notice {
        input.maintenance_notice = value.clone();
    }
    if let Some(value) = req.addons_enabled {
        input.addons_enabled = value;
    }
    if let Some(value) = req.enable_reviews {
        input.enable_reviews = value;
    }
    if let Some(value) = req.enable_wishlist {
        input.enable_wishlist = value;
    }
    if let Some(value) = req.enable_newsletter_signup {
        input.enable_newsletter_signup = value;
    }
    if let Some(value) = &req.about_content {
        input.about_content = value.clone();
    }
    if let Some(value) = &req.footer_sub_text {
        input.footer_sub_text = value.clone();
    }
    let updated = ConfigRecord {
        owner_id: input.owner_id.clone(),
        business_id,
        site_name: input.site_name.clone(),
        logo_url: input.logo_url.clone(),
        favicon_url: input.favicon_url.clone(),
        meta_tags: input.meta_tags.clone(),
        contact_email: input.contact_email.clone(),
        contact_number: input.contact_number.clone(),
        sender_email: input.sender_email.clone(),
        email_provider: input.email_provider.clone(),
        sender_name: input.sender_name.clone(),
        reply_to_email: input.reply_to_email.clone(),
        email_notifications_enabled: input.email_notifications_enabled,
        smtp_host: input.smtp_host.clone(),
        smtp_port: input.smtp_port,
        smtp_username: input.smtp_username.clone(),
        smtp_password_configured: current.smtp_password_configured
            || !input.smtp_password.is_empty(),
        website: input.website.clone(),
        maps_url: input.maps_url.clone(),
        address: input.address.clone(),
        city: input.city.clone(),
        zipcode: input.zipcode.clone(),
        country: input.country.clone(),
        instagram: input.instagram.clone(),
        maintenance_mode: input.maintenance_mode,
        maintenance_notice: input.maintenance_notice.clone(),
        addons_enabled: input.addons_enabled,
        enable_reviews: input.enable_reviews,
        enable_wishlist: input.enable_wishlist,
        enable_newsletter_signup: input.enable_newsletter_signup,
        about_content: input.about_content.clone(),
        footer_sub_text: input.footer_sub_text.clone(),
        business_slug: current.business_slug.clone(),
        business_name: current.business_name.clone(),
    };
    if service.update_config(business_id, input).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update config");
    }
    json_response(
        StatusCode::OK,
        &config::UpdateConfigResponse {
            message: "Config updated successfully".into(),
            config: Some(Box::new(config_payload(&updated))),
        },
    )
}

async fn send_test_email(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: config::SendTestEmailRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.recipient.is_empty() {
        return validation_error_response(vec!["recipient is required".into()]);
    }
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    if !user.is_business_admin() {
        return permission_denied();
    }
    if req.recipient.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "Recipient is required");
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let cfg = match service.get_config(business_id).await {
        Ok(cfg) => cfg,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load email settings",
            )
        }
    };
    if !cfg.email_notifications_enabled {
        return error(StatusCode::CONFLICT, "Email notifications are disabled");
    }
    let from = if !cfg.sender_name.is_empty() && !cfg.sender_email.is_empty() {
        format!("{} <{}>", cfg.sender_name, cfg.sender_email)
    } else {
        cfg.sender_email.clone()
    };
    if service
        .enqueue_test_email(&req.recipient, &from, &cfg.reply_to_email)
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to queue test email",
        );
    }
    json_response(
        StatusCode::OK,
        &config::SendTestEmailResponse {
            message: "Test email queued".into(),
            queued: true,
        },
    )
}

async fn get_industries() -> Response {
    json_response(
        StatusCode::OK,
        &config::GetIndustriesResponse {
            groups: industry_groups(),
        },
    )
}

async fn get_custom_domain(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let Some(Extension(user)) = auth_user else {
        return permission_denied();
    };
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_custom_domain(business_id).await {
        Ok(Some(item)) => json_response(
            StatusCode::OK,
            &config::GetCustomDomainResponse {
                domain: Some(Box::new(custom_domain_payload(
                    &item,
                    user.is_business_admin(),
                ))),
            },
        ),
        Ok(None) => json_response(StatusCode::OK, &config::GetCustomDomainResponse::default()),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get custom domain",
        ),
    }
}

async fn register_custom_domain(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: config::RegisterCustomDomainRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.domain.is_empty() {
        return validation_error_response(vec!["domain is required".into()]);
    }
    let (user, business_id) = match admin_business(&service, auth_user.as_ref()).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .register_custom_domain(user.user_id, business_id, &req.domain)
        .await
    {
        Ok(item) => json_response(
            StatusCode::OK,
            &config::RegisterCustomDomainResponse {
                domain: Some(Box::new(custom_domain_payload(&item, true))),
            },
        ),
        Err(DomainError::Conflict) => {
            error(StatusCode::CONFLICT, &DomainError::Conflict.to_string())
        }
        Err(error_value) => error(StatusCode::BAD_REQUEST, &error_value.to_string()),
    }
}

async fn verify_custom_domain(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: config::VerifyCustomDomainRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.verification_token.is_empty() {
        return validation_error_response(vec!["verification_token is required".into()]);
    }
    let (_, business_id) = match admin_business(&service, auth_user.as_ref()).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .verify_custom_domain(business_id, &req.verification_token)
        .await
    {
        Ok(item) => json_response(
            StatusCode::OK,
            &config::VerifyCustomDomainResponse {
                domain: Some(Box::new(custom_domain_payload(&item, false))),
            },
        ),
        Err(DomainError::InvalidToken) => {
            error(StatusCode::BAD_REQUEST, "Invalid verification token")
        }
        Err(DomainError::NotFound) => error(StatusCode::NOT_FOUND, "Custom domain not found"),
        Err(DomainError::Conflict) => {
            error(StatusCode::CONFLICT, &DomainError::Conflict.to_string())
        }
        Err(DomainError::DnsVerificationFailed) => error(
            StatusCode::BAD_REQUEST,
            "Custom domain DNS record does not match",
        ),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to verify custom domain",
        ),
    }
}

async fn remove_custom_domain(
    State(service): State<Arc<ConfigService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let (_, business_id) = match admin_business(&service, auth_user.as_ref()).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if service.remove_custom_domain(business_id).await.is_err() {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to remove custom domain",
        );
    }
    json_response(
        StatusCode::OK,
        &config::RemoveCustomDomainResponse {
            message: "Custom domain removed".into(),
        },
    )
}

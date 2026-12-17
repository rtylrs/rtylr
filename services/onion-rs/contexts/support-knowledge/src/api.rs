use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, validation_error_response,
};
use voxie_contracts::contracts::support::knowledge::v1::types::{
    Article, CreateArticleRequest, CreateArticleResponse, DeleteArticleResponse,
    ListArticlesRequest, ListArticlesResponse, UpdateArticleRequest, UpdateArticleResponse,
};

use crate::application::SupportKnowledgeService;
use crate::domain::{Article as DomainArticle, ArticleInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(service: Arc<SupportKnowledgeService>) -> Router {
    Router::new()
        .route(
            "/support/knowledge/v1/articles",
            get(list_articles).post(create_article),
        )
        .route(
            "/support/knowledge/v1/articles/{id}",
            axum::routing::put(update_article).delete(delete_article),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn article_payload(article: DomainArticle) -> Article {
    Article {
        id: article.id,
        business_id: article.business_id,
        title: article.title,
        slug: article.slug,
        body: article.body,
        category: article.category,
        is_published: article.is_published,
        views: article.views,
        created_at: format_time(article.created_at),
        updated_at: format_time(article.updated_at),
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

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_articles(
    State(service): State<Arc<SupportKnowledgeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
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
    let _ = ListArticlesRequest::default();
    let business_id = auth_user.business_id;
    let (items, total) = match service.list(business_id, page, page_size).await {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list articles",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListArticlesResponse {
            articles: items.into_iter().map(article_payload).collect(),
            total: total as i32,
            page,
            page_size,
        },
    )
}

async fn create_article(
    State(service): State<Arc<SupportKnowledgeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateArticleRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.title.is_empty() {
        violations.push("title is required".to_string());
    }
    if req.slug.is_empty() {
        violations.push("slug is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.title.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Title is required");
    }
    if req.slug.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Slug is required");
    }
    let id = match service
        .create(&ArticleInput {
            business_id: auth_user.business_id,
            title: req.title,
            slug: req.slug,
            body: req.body,
            category: req.category,
            is_published: req.is_published,
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create article",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateArticleResponse {
            article_id: id,
            message: "Article created".to_string(),
        },
    )
}

async fn update_article(
    State(service): State<Arc<SupportKnowledgeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateArticleRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if service
        .update(
            auth_user.business_id,
            req.id,
            &ArticleInput {
                business_id: auth_user.business_id,
                title: req.title,
                slug: req.slug,
                body: req.body,
                category: req.category,
                is_published: req.is_published,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update article",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateArticleResponse {
            message: "Article updated".to_string(),
        },
    )
}

async fn delete_article(
    State(service): State<Arc<SupportKnowledgeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if service.delete(auth_user.business_id, id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete article",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteArticleResponse {
            message: "Article deleted".to_string(),
        },
    )
}

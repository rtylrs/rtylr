use crate::{
    application::{AnalysisError, Delivery},
    domain::{analysis_tag, presets, INPUTS, METRICS, VIDEO_TYPES},
};
use axum::{
    extract::{OriginalUri, Path, RawQuery, State},
    http::HeaderMap,
    response::IntoResponse,
};
use axum::{
    http::{header, HeaderValue, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use onion_platform::http::first_query_value;
use onion_platform::http::json_response;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn router(service: Delivery) -> Router {
    Router::new()
        .route("/capabilities", get(capabilities))
        .route("/videos/info", get(video_info))
        .route("/images/{id}/info", get(analyze))
        .route("/images/{id}/analyze", get(analyze))
        .with_state(Arc::new(service))
}

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
        format!("{message}\n"),
    )
        .into_response()
}

async fn analyze(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let token = auth.strip_prefix("Bearer ").unwrap_or(auth);
    let get = |name: &str| first_query_value(query.as_deref(), name).unwrap_or_default();
    let info = uri.path().ends_with("/info");
    let mut metric = get("metric").trim().to_lowercase();
    if info || metric.is_empty() {
        metric = "info".into();
    }
    let mut raw = query.unwrap_or_default();
    if info {
        let mut pairs: Vec<_> = url::form_urlencoded::parse(raw.as_bytes())
            .filter(|(k, _)| k != "metric")
            .collect();
        pairs.push(("metric".into(), "info".into()));
        raw = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
    }
    let path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy();
    let access = match service.access(token, &path, &raw).await {
        Ok(access) => access,
        Err(message) => return error(StatusCode::FORBIDDEN, message),
    };
    let value = |name: &str| first_query_value(Some(&raw), name).unwrap_or_default();
    let out = match service
        .analyze(access, &id, &metric, &value("x"), &value("y"))
        .await
    {
        Ok(bytes) => bytes,
        Err(AnalysisError::UnknownMetric) => {
            return error(StatusCode::BAD_REQUEST, "unsupported analysis metric")
        }
        Err(AnalysisError::Missing) => return error(StatusCode::NOT_FOUND, "file not found"),
        Err(AnalysisError::NotImage) => {
            return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "file is not an image")
        }
        Err(AnalysisError::Failed) => {
            return error(StatusCode::INTERNAL_SERVER_ERROR, "image analysis failed")
        }
    };
    let mut response = if metric == "info" {
        match serde_json::from_slice::<Box<serde_json::value::RawValue>>(&out) {
            Ok(payload) => json_response(StatusCode::OK, &payload),
            Err(_) => error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid image analysis response",
            ),
        }
    } else {
        let text = String::from_utf8_lossy(&out);
        json_response(
            StatusCode::OK,
            &BTreeMap::from([
                ("id", id.as_str()),
                ("metric", metric.as_str()),
                ("value", text.trim()),
            ]),
        )
    };
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    if let Ok(tag) = HeaderValue::from_str(&analysis_tag(&id, &metric)) {
        headers.insert(header::ETAG, tag);
    }
    if let Ok(key) = HeaderValue::from_str(&format!("cdn-file-{id}")) {
        headers.insert("surrogate-key", key);
    }
    response
}

#[derive(Serialize)]
struct VideoCapabilities {
    upload_supported: bool,
    transform_supported: bool,
    accepted_mime_types: &'static [&'static str],
}

async fn video_info() -> Response {
    json_response(
        StatusCode::OK,
        &VideoCapabilities {
            upload_supported: true,
            transform_supported: false,
            accepted_mime_types: VIDEO_TYPES,
        },
    )
}

type Labels = &'static [&'static str];

#[derive(Serialize)]
struct ImageCapabilities {
    formats: Labels,
    inputs: Labels,
    fits: Labels,
    classes: BTreeMap<&'static str, &'static str>,
    effects: Labels,
    quality: Labels,
    geometry: Labels,
    query_aliases: Labels,
    endpoints: Labels,
    purge: Labels,
    analysis: Labels,
    security: Labels,
}

async fn capabilities() -> Response {
    let mut response = json_response(
        StatusCode::OK,
        &ImageCapabilities {
            formats: &["auto", "avif", "webp", "jpeg", "png", "gif", "tiff"],
            inputs: INPUTS,
            fits: &[
                "bounds", "cover", "crop", "contain", "fill", "limit", "pad", "scale",
            ],
            classes: presets(),
            effects: &[
                "blur",
                "sharpen",
                "grayscale",
                "brightness",
                "contrast",
                "saturation",
                "normalize",
                "negate",
                "invert",
                "sepia",
                "hue",
                "gamma",
                "colorize",
                "tint",
                "duotone",
                "pixelate",
                "posterize",
                "threshold",
                "edge",
                "emboss",
                "vignette",
                "median",
                "oil",
                "trim",
                "text",
                "watermark",
                "radius",
                "opacity",
                "flip",
                "flop",
            ],
            quality: &[
                "1-100",
                "auto",
                "auto:best",
                "auto:good",
                "auto:eco",
                "auto:low",
            ],
            geometry: &[
                "width",
                "height",
                "dpr",
                "aspect-ratio",
                "crop",
                "precrop",
                "x/y",
                "gravity",
                "canvas",
                "pad",
                "border",
            ],
            query_aliases: &[
                "w/width",
                "h/height",
                "q/quality",
                "f/format",
                "g/gravity",
                "b/background/bg-color/background-color",
                "ar/aspect/aspect-ratio",
                "class/preset",
                "text/txt/caption",
                "watermark/wm/wm-text",
                "t",
            ],
            endpoints: &[
                "GET /upload?url=...",
                "GET /upload?id=...",
                "GET /upload/plan",
                "GET /upload/responsive",
                "GET /upload/variants",
                "GET /images/{id}",
                "GET /images/{id}/plan",
                "GET /images/{id}/responsive",
                "GET /images/{id}/variants",
                "GET /images/{id}/info",
                "GET /images/{id}/analyze",
                "POST /sign",
            ],
            purge: &[
                "PURGE /images/{id}",
                "PURGE /files/{id}",
                "PURGE /upload?url=...",
                "POST /purge",
            ],
            analysis: METRICS,
            security: &[
                "optional expires/sig signed delivery",
                "private-IP remote fetch blocking",
                "bounded transform dimensions",
                "bounded media-engine concurrency",
            ],
        },
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400, stale-while-revalidate=604800"),
    );
    response
}

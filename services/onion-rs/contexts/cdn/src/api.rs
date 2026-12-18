use crate::domain::{presets, METRICS, VIDEO_TYPES};
use axum::{
    http::{header, HeaderValue, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use onion_platform::http::json_response;
use serde::Serialize;
use std::collections::BTreeMap;

pub fn router() -> Router {
    Router::new()
        .route("/capabilities", get(capabilities))
        .route("/videos/info", get(video_info))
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
            inputs: &[
                "avif", "gif", "heic", "heif", "jpeg", "jxl", "png", "tiff", "webp",
            ],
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

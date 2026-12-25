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
        .route("/files/{id}", get(file).fallback(purge_file))
        .route("/images/{id}", get(transformed).fallback(purge_file))
        .route(
            "/upload",
            axum::routing::post(upload)
                .get(delivery::read)
                .fallback(purge_upload)
                .layer(axum::extract::DefaultBodyLimit::max(service.max_upload)),
        )
        .route("/purge", axum::routing::post(purge_control))
        .route("/sign", axum::routing::post(sign))
        .route("/images/{id}/info", get(analyze))
        .route("/images/{id}/responsive", get(image_responsive))
        .route("/upload/responsive", get(upload_responsive))
        .route("/upload/plan", get(plans::upload))
        .route("/upload/variants", get(plans::upload))
        .route("/images/{id}/plan", get(plans::image))
        .route("/images/{id}/variants", get(plans::image))
        .route("/images/{id}/analyze", get(analyze))
        .with_state(Arc::new(service))
}

mod delivery;
mod plans;

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(header::X_CONTENT_TYPE_OPTIONS, "nosniff")],
        format!("{message}\n"),
    )
        .into_response()
}

const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const UPLOAD_CACHE: &str = "public, max-age=86400, stale-while-revalidate=604800";

async fn image_responsive(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let query = uri.query().unwrap_or_default();
    let path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy();
    let access = service
        .access(bearer(&headers), &path, query)
        .await
        .map_err(|msg| error(StatusCode::FORBIDDEN, msg))?;
    service
        .catalog
        .file(access, &id)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "file not found"))?;
    Ok(cached(
        &crate::responsive::build(&service.base_url, &id, "", query),
        IMMUTABLE,
    ))
}

async fn upload_responsive(
    State(service): State<Arc<Delivery>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let source = first_query_value(query.as_deref(), "url").unwrap_or_default();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    crate::purge::target(source.trim(), &service.base_url, host)
        .map_err(|msg| error(StatusCode::BAD_REQUEST, msg))?;
    Ok(cached(
        &crate::responsive::build(
            &service.base_url,
            "",
            source.trim(),
            query.as_deref().unwrap_or_default(),
        ),
        UPLOAD_CACHE,
    ))
}

fn cached(value: &impl Serialize, cache: &'static str) -> Response {
    let mut response = json_response(StatusCode::OK, value);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response
}

fn multipart_error(err: axum::extract::multipart::MultipartError) -> Response {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        error(StatusCode::PAYLOAD_TOO_LARGE, "request too large")
    } else {
        error(StatusCode::BAD_REQUEST, "invalid multipart form")
    }
}

async fn upload(
    State(service): State<Arc<Delivery>>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    use crate::application::Writer;
    use axum::extract::{FromRequest, Multipart};
    let Writer::Tenant(business) = writer(&service, request.headers()).await? else {
        return Err(error(
            StatusCode::FORBIDDEN,
            "no tenant scope for this credential",
        ));
    };
    static UPLOAD_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _slot = UPLOAD_SLOTS
        .acquire()
        .await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "upload failed"))?;
    let mut visibility = first_query_value(request.uri().query(), "visibility");
    let mut form = Multipart::from_request(request, &())
        .await
        .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid multipart form"))?;
    let mut file = None;
    while let Some(field) = form.next_field().await.map_err(multipart_error)? {
        let name = field.file_name().unwrap_or_default();
        match field.name() {
            Some("file") if !name.is_empty() && file.is_none() => {
                let filename = name.rsplit('/').next().unwrap_or_default().to_owned();
                let declared = field
                    .content_type()
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                file = Some((
                    filename,
                    declared,
                    field.bytes().await.map_err(multipart_error)?,
                ));
            }
            Some("visibility") if name.is_empty() && visibility.is_none() => {
                visibility = Some(field.text().await.map_err(multipart_error)?);
            }
            _ => {}
        }
    }
    let (name, declared, data) =
        file.ok_or_else(|| error(StatusCode::BAD_REQUEST, "missing file field"))?;
    if data.is_empty() {
        return Err(error(StatusCode::BAD_REQUEST, "empty file"));
    }
    let public = visibility
        .as_deref()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("public"));
    let uploaded = service
        .upload(business, name, &declared, data, public)
        .await
        .map_err(upload_failure)?;
    Ok(json_response(StatusCode::CREATED, &uploaded))
}

fn upload_failure(err: crate::upload::Failure) -> Response {
    use crate::upload::Failure;
    match err {
        Failure::Failed => error(StatusCode::INTERNAL_SERVER_ERROR, "upload failed"),
        Failure::Unsupported => error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported or unreadable file",
        ),
        Failure::Blocked => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "image rejected by content policy",
        ),
        Failure::Unconfigured => error(
            StatusCode::NOT_IMPLEMENTED,
            "file uploads are not configured on this server",
        ),
    }
}

fn bearer(headers: &HeaderMap) -> &str {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    auth.strip_prefix("Bearer ").unwrap_or(auth)
}

async fn writer(
    service: &Delivery,
    headers: &HeaderMap,
) -> Result<crate::application::Writer, Response> {
    use crate::application::CredentialError;
    service
        .writer(bearer(headers))
        .await
        .map_err(|err| match err {
            CredentialError::Unauthorized => error(StatusCode::UNAUTHORIZED, "unauthorized"),
            CredentialError::Forbidden => error(StatusCode::FORBIDDEN, "forbidden"),
        })
}

fn no_store(value: &impl Serialize) -> Response {
    cached(value, "no-store")
}

#[derive(Default, serde::Deserialize)]
struct PurgeInput {
    id: Option<String>,
    url: Option<String>,
}

fn purge_error(failure: crate::purge::Failure) -> Response {
    use crate::purge::Failure;
    match failure {
        Failure::Invalid => error(StatusCode::BAD_REQUEST, "invalid purge request"),
        Failure::Missing => error(StatusCode::NOT_FOUND, "file not found"),
        Failure::Internal => error(StatusCode::INTERNAL_SERVER_ERROR, "purge failed"),
    }
}

async fn purge_file(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    method: axum::http::Method,
    headers: HeaderMap,
) -> Result<Response, Response> {
    if method.as_str() != "PURGE" {
        return Err(error(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed"));
    }
    let caller = writer(&service, &headers).await?;
    Ok(no_store(
        &service.purge_file(caller, &id).await.map_err(purge_error)?,
    ))
}

async fn purge_upload(
    State(service): State<Arc<Delivery>>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    if request.method().as_str() != "PURGE" {
        return Err(error(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed"));
    }
    let caller = writer(&service, request.headers()).await?;
    let query = request.uri().query();
    let input = PurgeInput {
        id: first_query_value(query, "id"),
        url: first_query_value(query, "url"),
    };
    purge(&service, caller, input, request.headers(), "missing url").await
}

async fn purge_control(
    State(service): State<Arc<Delivery>>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let caller = writer(&service, &parts.headers).await?;
    let input = decode(body, "invalid purge request").await?;
    purge(&service, caller, input, &parts.headers, "missing id or url").await
}

async fn purge(
    service: &Delivery,
    caller: crate::application::Writer,
    input: PurgeInput,
    headers: &HeaderMap,
    missing: &str,
) -> Result<Response, Response> {
    let id = input.id.as_deref().unwrap_or_default().trim();
    let url = input.url.as_deref().unwrap_or_default().trim();
    let result = if !id.is_empty() {
        service.purge_file(caller, id).await
    } else if !url.is_empty() {
        let host = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        service.purge_url(caller, url, host).await
    } else {
        return Err(error(StatusCode::BAD_REQUEST, missing));
    };
    Ok(no_store(&result.map_err(purge_error)?))
}

async fn decode<T: serde::de::DeserializeOwned + Default>(
    body: axum::body::Body,
    message: &str,
) -> Result<T, Response> {
    let invalid = || error(StatusCode::BAD_REQUEST, message);
    let bytes = axum::body::to_bytes(body, 4 << 20)
        .await
        .map_err(|_| invalid())?;
    Ok(serde_json::Deserializer::from_slice(&bytes)
        .into_iter::<Option<T>>()
        .next()
        .ok_or_else(invalid)?
        .map_err(|_| invalid())?
        .unwrap_or_default())
}

async fn sign(
    State(service): State<Arc<Delivery>>,
    request: axum::extract::Request,
) -> Result<Response, Response> {
    let caller = writer(&service, request.headers()).await?;
    if service.secret.is_empty() {
        return Err(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "signing is not configured",
        ));
    }
    let input = decode(request.into_body(), "invalid sign request").await?;
    let result = service.sign(caller, input).await.map_err(|message| {
        error(
            if message == "file not found" {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::BAD_REQUEST
            },
            message,
        )
    })?;
    Ok(no_store(&result))
}

fn conditional(headers: &HeaderMap, tag: &str) -> bool {
    let value = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .trim();
    value == "*"
        || value
            .split(',')
            .map(str::trim)
            .any(|s| s.strip_prefix("W/").unwrap_or(s) == tag)
}

fn delivery_cache(access: &crate::domain::Access, uri: &axum::http::Uri) -> String {
    if !matches!(access, crate::domain::Access::Signed) {
        return IMMUTABLE.into();
    }
    let remaining = first_query_value(uri.query(), "expires")
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or_default()
        - chrono::Utc::now().timestamp();
    if remaining > 0 {
        format!("private, max-age={remaining}")
    } else {
        "private, no-store".into()
    }
}

async fn transformed(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    method: axum::http::Method,
    headers: HeaderMap,
) -> Result<Response, Response> {
    use crate::transform::{Query, Transform};
    let raw = uri.query().unwrap_or_default();
    let path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy();
    let access = service
        .access(bearer(&headers), &path, raw)
        .await
        .map_err(|msg| error(StatusCode::FORBIDDEN, msg))?;
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let Some(params) = Transform::parse(&Query::parse(raw), accept, false)
        .map_err(|msg| error(StatusCode::BAD_REQUEST, &msg))?
    else {
        let location = format!("{}/files/{}", service.base_url, id);
        let escaped = location
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&#34;")
            .replace('\'', "&#39;");
        return Response::builder()
            .status(StatusCode::TEMPORARY_REDIRECT)
            .header(header::LOCATION, location)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(axum::body::Body::from(format!(
                "<a href=\"{escaped}\">Temporary Redirect</a>.\n\n"
            )))
            .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid url"));
    };
    let cache = delivery_cache(&access, &uri);
    let file = service
        .catalog
        .file(access, &id)
        .await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"))?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "file not found"))?;
    let tag = format!("\"{}\"", params.key(&file.uuid));
    let mut response = Response::builder()
        .header(header::ETAG, &tag)
        .header(header::CACHE_CONTROL, cache)
        .header(
            "surrogate-key",
            format!(
                "cdn-file-{} cdn-variant-{}",
                file.uuid,
                params.key("variant")
            ),
        )
        .header("voxire-cdn-transform", &params.chain);
    if params.vary {
        response = response.header(header::VARY, "Accept")
    }
    let failed = || {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "image transformation failed",
        )
    };
    if conditional(&headers, &tag) {
        return response
            .status(StatusCode::NOT_MODIFIED)
            .body(axum::body::Body::empty())
            .map_err(|_| failed());
    }
    response = response.header(header::CONTENT_TYPE, params.mime());
    if method == axum::http::Method::HEAD {
        return response
            .body(axum::body::Body::empty())
            .map_err(|_| failed());
    }
    let storage = service.storage.as_ref().ok_or_else(|| {
        error(
            StatusCode::NOT_IMPLEMENTED,
            "image storage is not configured",
        )
    })?;
    let key = service
        .transformed(file, params)
        .await
        .map_err(|_| failed())?;
    let object = storage.get(&key).await.map_err(|_| failed())?;
    if object.meta.size > 0 {
        response = response.header(header::CONTENT_LENGTH, object.meta.size)
    }
    response
        .body(axum::body::Body::from_stream(object.into_stream()))
        .map_err(|_| failed())
}

async fn file(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    method: axum::http::Method,
    headers: HeaderMap,
) -> Response {
    let path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy();
    let access = match service
        .access(bearer(&headers), &path, uri.query().unwrap_or_default())
        .await
    {
        Ok(access) => access,
        Err(message) => return error(StatusCode::FORBIDDEN, message),
    };
    let cache = delivery_cache(&access, &uri);
    let meta = match service.catalog.file(access, &id).await {
        Ok(Some(meta)) => meta,
        Ok(None) => return error(StatusCode::NOT_FOUND, "file not found"),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
    };
    let tag = format!("\"{}\"", meta.uuid);
    let mut response = Response::builder()
        .header(header::ETAG, &tag)
        .header(header::CACHE_CONTROL, cache)
        .header(
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{}\"", filename(&meta.name)),
        );
    if let Some(created) = meta.created {
        response = response.header(
            header::LAST_MODIFIED,
            created.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        );
    }
    let mut size = meta.size;
    let body = if conditional(&headers, &tag) {
        response = response.status(StatusCode::NOT_MODIFIED);
        size = 0;
        axum::body::Body::empty()
    } else {
        response = response.header(header::CONTENT_TYPE, meta.mime);
        if method == axum::http::Method::HEAD {
            axum::body::Body::empty()
        } else {
            let Some(storage) = &service.storage else {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "failed to retrieve file");
            };
            let Ok(object) = storage.get(&meta.key).await else {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "failed to retrieve file");
            };
            if object.meta.size > 0 {
                size = object.meta.size.min(i64::MAX as u64) as i64;
            }
            axum::body::Body::from_stream(object.into_stream())
        }
    };
    if size > 0 {
        response = response.header(header::CONTENT_LENGTH, size);
    }
    response
        .body(body)
        .unwrap_or_else(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"))
}

fn filename(name: &str) -> String {
    let mut result = String::new();
    for ch in name.chars() {
        if result.len() >= 200 {
            break;
        }
        match ch {
            '\0'..='\x1f' | '\x7f' => continue,
            '"' | '/' | '\\' => result.push('_'),
            _ => result.push(ch),
        }
    }
    let name = result.trim_matches([' ', '.']);
    if name.is_empty() {
        "download".into()
    } else {
        name.into()
    }
}

async fn analyze(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let token = bearer(&headers);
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
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(IMMUTABLE));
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
        HeaderValue::from_static(UPLOAD_CACHE),
    );
    response
}

#[cfg(test)]
mod upload_failure_tests {
    use super::{upload_failure, StatusCode};
    use crate::upload::Failure;

    #[test]
    fn each_upload_failure_has_its_own_status() {
        for (failure, status) in [
            (Failure::Failed, StatusCode::INTERNAL_SERVER_ERROR),
            (Failure::Unsupported, StatusCode::UNSUPPORTED_MEDIA_TYPE),
            (Failure::Blocked, StatusCode::UNPROCESSABLE_ENTITY),
            (Failure::Unconfigured, StatusCode::NOT_IMPLEMENTED),
        ] {
            assert_eq!(upload_failure(failure).status(), status);
        }
    }
}

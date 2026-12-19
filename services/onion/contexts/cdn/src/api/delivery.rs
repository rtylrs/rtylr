use super::{bearer, conditional, delivery_cache, error, plans, Delivery};
use crate::{
    domain::{cache_key, Access, INPUTS},
    proxy,
    purge::{target, Target},
    transform::{Query, Transform},
    upload::{detect, extension},
};
use axum::{
    body::{Body, Bytes},
    extract::{OriginalUri, State},
    http::{header, HeaderMap, Method, StatusCode},
    response::Response,
};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};

fn redirect(location: String) -> Result<Response, Response> {
    Response::builder()
        .status(StatusCode::TEMPORARY_REDIRECT)
        .header(header::LOCATION, location)
        .body(Body::empty())
        .map_err(|_| {
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid canonical image url",
            )
        })
}

fn image(mime: &str) -> bool {
    mime.strip_prefix("image/")
        .is_some_and(|kind| INPUTS.contains(&kind))
}

fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "image not found")
}
fn unavailable() -> Response {
    error(StatusCode::BAD_GATEWAY, "remote image unavailable")
}

pub(super) async fn read(
    State(service): State<Arc<Delivery>>,
    OriginalUri(uri): OriginalUri,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, Response> {
    let raw = uri.query().unwrap_or_default();
    let access = service
        .access(bearer(&headers), "/upload", raw)
        .await
        .map_err(|m| error(StatusCode::FORBIDDEN, m))?;
    let cache = delivery_cache(&access, &uri);
    let query = Query::parse(raw);
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let parse = || {
        Transform::parse_with_negotiation(&query, accept, true, false)
            .map_err(|m| error(StatusCode::BAD_REQUEST, &m))
    };
    let id = query.get("id").trim();
    let base = &service.base_url;
    if !id.is_empty() {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(error(StatusCode::BAD_REQUEST, "invalid file id"));
        }
        if parse()?.is_some()
            && service
                .catalog
                .file(access, id)
                .await
                .ok()
                .flatten()
                .is_some_and(|f| image(&f.mime.to_ascii_lowercase()))
        {
            return redirect(plans::read_url(base, id, "", &query));
        }
        return redirect(format!("{base}/files/{id}"));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let source = query.get("url").trim();
    let target = target(source, base, host).map_err(|m| error(StatusCode::BAD_REQUEST, m))?;
    let head = method == Method::HEAD;
    let mut response = Response::builder();
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _permit = SLOTS.acquire().await.map_err(|_| unavailable())?;
    let (params, seed, mime, size, data) = match target {
        Target::File(id) => {
            let url = url::Url::parse(base)
                .and_then(|u| u.join(source))
                .map_err(|_| error(StatusCode::BAD_REQUEST, "invalid url"))?;
            if uuid::Uuid::parse_str(&id).is_ok() && !url.path().starts_with("/images/") {
                let inner = Query::parse(url.query().unwrap_or_default());
                let format = ["format", "f"]
                    .into_iter()
                    .map(|k| inner.get(k).trim())
                    .find(|v| !v.is_empty())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if matches!(format.as_str(), "source" | "original") {
                    return redirect(format!("{base}/files/{id}"));
                }
                return redirect(plans::read_url(base, &id, "", &inner));
            }
            return redirect(format!(
                "{base}{}",
                &url[url::Position::BeforePath..url::Position::AfterQuery]
            ));
        }
        Target::Storage(key) => {
            let storage = service
                .storage
                .as_ref()
                .ok_or_else(|| error(StatusCode::NOT_FOUND, "404 page not found"))?;
            let suffix = key
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .unwrap_or_default();
            let mime = format!(
                "image/{}",
                match suffix.as_str() {
                    "jpg" => "jpeg",
                    "tif" => "tiff",
                    v => v,
                }
            );
            if !image(&mime) {
                return Err(error(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "unsupported image type",
                ));
            }
            let params = parse()?;
            if let ["originals", name] | ["transformed", name, _] =
                key.split('/').collect::<Vec<_>>().as_slice()
            {
                let uuid = name.split('.').next().unwrap_or_default();
                let file = service
                    .catalog
                    .file(access, uuid)
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(not_found)?;
                if key.starts_with("originals/") && file.key != key {
                    return Err(not_found());
                }
            } else if !matches!(access, Access::Signed) {
                return Err(not_found());
            }
            let transform = params
                .as_ref()
                .is_some_and(|p| p.explicit || Some(p.format.as_str()) != extension(&mime));
            if !transform {
                let tag = format!("\"{}\"", cache_key(&["upload-url-storage", &key]));
                response = response
                    .header(header::ETAG, &tag)
                    .header(header::CACHE_CONTROL, cache);
                if conditional(&headers, &tag) {
                    return response
                        .status(StatusCode::NOT_MODIFIED)
                        .body(Body::empty())
                        .map_err(|_| not_found());
                }
                response = response.header(header::CONTENT_TYPE, mime);
                if head {
                    return response.body(Body::empty()).map_err(|_| not_found());
                }
                let object = storage.get(&key).await.map_err(|_| not_found())?;
                return response
                    .header(header::CONTENT_LENGTH, object.meta.size)
                    .body(Body::from_stream(object.into_stream()))
                    .map_err(|_| not_found());
            }
            let (size, data) = if head {
                (0, Bytes::new())
            } else {
                let object = storage.get(&key).await.map_err(|_| not_found())?;
                let size = object.meta.size;
                if size > service.max_upload as u64 {
                    return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "image too large"));
                }
                (size as i64, object.bytes().await.map_err(|_| not_found())?)
            };
            (params, format!("storage:{key}"), mime, size, data)
        }
        Target::Remote(url) => {
            let params = parse()?;
            let remote = tokio::time::timeout(
                Duration::from_secs(15),
                proxy::fetch(
                    &url,
                    head,
                    params.is_none().then_some(&headers),
                    service.max_upload,
                ),
            )
            .await
            .map_err(|_| unavailable())?
            .map_err(|e| match e {
                proxy::Failure::Unavailable => unavailable(),
                proxy::Failure::TooLarge => {
                    error(StatusCode::PAYLOAD_TOO_LARGE, "remote image too large")
                }
            })?;
            let mut mime = remote
                .headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if mime.is_empty() {
                mime = detect("", &remote.data[..remote.data.len().min(512)])
                    .unwrap_or_default()
                    .to_owned()
            }
            let transform = params
                .as_ref()
                .is_some_and(|p| p.explicit || Some(p.format.as_str()) != extension(&mime));
            if remote.unchanged || !transform {
                for h in [header::ETAG, header::LAST_MODIFIED] {
                    if let Some(value) = remote.headers.get(&h) {
                        response = response.header(h, value)
                    }
                }
            }
            if remote.unchanged {
                return response
                    .status(StatusCode::NOT_MODIFIED)
                    .body(Body::empty())
                    .map_err(|_| unavailable());
            }
            if !image(&mime) {
                return Err(error(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "remote url is not a supported image",
                ));
            }
            if !transform {
                if remote.size > 0 {
                    response = response.header(header::CONTENT_LENGTH, remote.size)
                }
                return response
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::CACHE_CONTROL, cache)
                    .body(Body::from(remote.data))
                    .map_err(|_| unavailable());
            }
            (
                params,
                format!("remote:{url}"),
                mime,
                remote.size,
                Bytes::from(remote.data),
            )
        }
    };
    let p = params.ok_or_else(unavailable)?;
    let family = cache_key(&["upload-url-seed", &seed]);
    if p.vary {
        response = response.header(header::VARY, "Accept")
    }
    response = response
        .header(header::CACHE_CONTROL, cache)
        .header("voxire-cdn-transform", &p.chain)
        .header(
            "surrogate-key",
            format!("cdn-upload-url-{family} cdn-variant-{}", p.key("variant")),
        );
    if head {
        return response
            .header(header::CONTENT_TYPE, p.mime())
            .body(Body::empty())
            .map_err(|_| unavailable());
    }
    let hash = format!("{:x}", Sha256::digest(&data));
    let key = cache_key(&["upload-url-transform", &seed, &hash, &p.key("params")]);
    let tag = format!("\"{key}\"");
    response = response.header(
        "voxire-cdn-info",
        format!(
            "ifsz={size} ifmt={} ofmt={}",
            extension(&mime).unwrap_or("bin"),
            p.format
        ),
    );
    if conditional(&headers, &tag) {
        return response
            .header(header::ETAG, tag)
            .status(StatusCode::NOT_MODIFIED)
            .body(Body::empty())
            .map_err(|_| unavailable());
    }
    let path = format!("upload-url-transformed/{family}/{key}.{}", p.extension());
    if let Some(store) = &service.storage {
        if let Ok(hit) = store.get(&path).await {
            return response
                .header(header::ETAG, tag)
                .header(header::CONTENT_TYPE, p.mime())
                .header(header::CONTENT_LENGTH, hit.meta.size)
                .body(Body::from_stream(hit.into_stream()))
                .map_err(|_| unavailable());
        }
    }
    let (tag, mime, body) = match service.analyzer.convert(&data, &p).await {
        Ok(output) => {
            let output = Bytes::from(output);
            if let Some(store) = &service.storage {
                if store
                    .upload(&path, &p.mime(), output.clone())
                    .await
                    .is_err()
                {
                    eprintln!("CDN transformed image cache write failed")
                }
            }
            (tag, p.mime(), output)
        }
        Err(_) => {
            let tag = format!("\"{}\"", cache_key(&["upload-url-original", &seed, &hash]));
            if conditional(&headers, &tag) {
                return response
                    .header(header::ETAG, tag)
                    .status(StatusCode::NOT_MODIFIED)
                    .body(Body::empty())
                    .map_err(|_| unavailable());
            }
            (tag, mime, data)
        }
    };
    response
        .header(header::ETAG, tag)
        .header(header::CONTENT_TYPE, mime)
        .body(Body::from(body))
        .map_err(|_| unavailable())
}

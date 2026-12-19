use super::{bearer, cached, error, Delivery, IMMUTABLE, UPLOAD_CACHE};
use crate::{
    domain::cache_key,
    purge::{target, Target},
    transform::{Query, Transform},
};
use axum::{
    extract::{OriginalUri, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode, Uri},
    response::Response,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default, Serialize)]
struct Plan {
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    source_url: String,
    url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    chain: String,
    format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<i64>,
    content_type: String,
    cache_control: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    vary: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    surrogate_keys: Vec<String>,
    transform_explicit: bool,
    original: bool,
}

#[derive(Default, Serialize)]
struct Variant {
    class: String,
    url: String,
    chain: String,
    format: String,
    quality: i64,
    content_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<i64>,
}

#[derive(Serialize)]
struct Variants {
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    source_url: String,
    variants: BTreeMap<String, Variant>,
}

struct Source<'a> {
    base: &'a str,
    id: &'a str,
    raw: &'a str,
    mime: String,
    tag: String,
}

impl Source<'_> {
    fn cache(&self) -> &'static str {
        if self.id.is_empty() {
            UPLOAD_CACHE
        } else {
            IMMUTABLE
        }
    }

    fn read_url(&self, query: &Query) -> String {
        read_url(self.base, self.id, self.raw, query)
    }
}

pub(super) fn read_url(base: &str, id: &str, source: &str, query: &Query) -> String {
    let mut params = query.filtered();
    if params.0.is_empty() {
        params.set("t", "f_webp")
    } else if ["format", "f", "t", "auto"]
        .iter()
        .all(|key| params.get(key).is_empty())
    {
        params.set("format", "webp")
    }
    if id.is_empty() {
        params.set("url", source);
        format!("{base}/upload?{}", params.encoded())
    } else {
        format!("{base}/images/{id}?{}", params.encoded())
    }
}

impl Source<'_> {
    fn plan(&self, query: &Query, accept: &str) -> Result<Plan, String> {
        let stored = !self.id.is_empty();
        let mut response = Plan {
            id: self.id.into(),
            source_url: self.raw.into(),
            cache_control: self.cache(),
            ..Default::default()
        };
        let Some(mut p) = Transform::parse_with_negotiation(query, accept, true, stored)? else {
            response.original = true;
            response.url = if stored {
                format!("{}/files/{}", self.base, self.id)
            } else {
                self.read_url(query)
            };
            response.format = if stored {
                crate::upload::extension(&self.mime).unwrap_or("bin")
            } else {
                "source"
            }
            .into();
            response.content_type = self.mime.clone();
            return Ok(response);
        };
        response.transform_explicit = p.explicit;
        if p.vary {
            response.vary.push("Accept")
        }
        let mut read = query.filtered();
        if stored {
            if ["format", "f", "auto"]
                .iter()
                .all(|key| read.get(key).is_empty())
            {
                read.set("format", &p.format)
            }
            p = Transform::parse(&read, accept, true)?.ok_or("invalid format")?;
        }
        response.url = self.read_url(&read);
        response.surrogate_keys = vec![
            self.tag.clone(),
            format!("cdn-variant-{}", p.key("variant")),
        ];
        response.content_type = p.mime();
        response.chain = p.chain;
        response.quality = Some(p.quality);
        response.format = p.format;
        Ok(response)
    }

    fn variants(&self, query: &Query, accept: &str) -> Result<Variants, String> {
        let requested = query.get("classes").trim();
        let classes: Vec<String> = if requested.is_empty() {
            [
                "thumb",
                "card",
                "gallery",
                "hero",
                "og",
                "product",
                "product-thumb",
                "pos",
                "pos-thumb",
                "lqip",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect()
        } else {
            requested
                .split([',', ' ', ';'])
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_lowercase)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        let mut variants = BTreeMap::new();
        let mut params = query.filtered();
        for class in classes {
            params.set("class", &class);
            let mut variant = Variant {
                class: class.clone(),
                url: self.read_url(&params),
                content_type: "application/octet-stream".into(),
                ..Default::default()
            };
            if let Some(p) = Transform::parse_with_negotiation(&params, accept, true, false)? {
                variant.content_type = p.mime();
                variant.chain = p.chain;
                variant.format = p.format;
                variant.quality = p.quality;
                variant.width = (p.width != 0).then_some(p.width);
                variant.height = (p.height != 0).then_some(p.height);
            }
            variants.insert(class, variant);
        }
        Ok(Variants {
            id: self.id.into(),
            source_url: self.raw.into(),
            variants,
        })
    }
}

pub(super) async fn image(
    State(service): State<Arc<Delivery>>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    respond(&service, &id, &uri, &headers).await
}
pub(super) async fn upload(
    State(service): State<Arc<Delivery>>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Response, Response> {
    respond(&service, "", &uri, &headers).await
}
async fn respond(
    service: &Delivery,
    path_id: &str,
    uri: &Uri,
    headers: &HeaderMap,
) -> Result<Response, Response> {
    let raw = uri.query().unwrap_or_default();
    let query = Query::parse(raw);
    let variants = uri.path().ends_with("/variants");
    let id = if path_id.is_empty() && !variants {
        query.get("id").trim()
    } else {
        path_id
    };
    let mut source = Source {
        base: &service.base_url,
        id,
        raw: "",
        mime: "application/octet-stream".into(),
        tag: String::new(),
    };
    if !variants || !path_id.is_empty() {
        let path = percent_encoding::percent_decode_str(uri.path()).decode_utf8_lossy();
        let access = service
            .access(bearer(headers), &path, raw)
            .await
            .map_err(|m| error(StatusCode::FORBIDDEN, m))?;
        if !id.is_empty() {
            if uuid::Uuid::parse_str(id).is_err() {
                return Err(error(
                    StatusCode::BAD_REQUEST,
                    if path_id.is_empty() {
                        "invalid file id"
                    } else {
                        "invalid image id"
                    },
                ));
            }
            let file = service
                .catalog
                .file(access, id)
                .await
                .ok()
                .flatten()
                .ok_or_else(|| error(StatusCode::NOT_FOUND, "file not found"))?;
            source.mime = file.mime;
            source.tag = format!("cdn-file-{id}");
        }
    }
    if id.is_empty() {
        source.raw = query.get("url").trim();
        let host = headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        let seed = match target(source.raw, source.base, host)
            .map_err(|m| error(StatusCode::BAD_REQUEST, m))?
        {
            Target::Remote(url) => format!("remote:{url}"),
            Target::Storage(key) => format!("storage:{key}"),
            Target::File(_) => source.raw.into(),
        };
        source.tag = format!("cdn-upload-url-{}", cache_key(&["upload-url-seed", &seed]));
    }
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let invalid = |msg: String| error(StatusCode::BAD_REQUEST, &msg);
    let (mut response, vary) = if variants {
        (
            cached(
                &source.variants(&query, accept).map_err(invalid)?,
                source.cache(),
            ),
            true,
        )
    } else {
        let plan = source.plan(&query, accept).map_err(invalid)?;
        (cached(&plan, source.cache()), !plan.vary.is_empty())
    };
    if vary {
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("Accept"));
    }
    Ok(response)
}

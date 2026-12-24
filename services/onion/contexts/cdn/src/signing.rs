use crate::{
    application::{Delivery, Writer},
    domain::{escape, signature},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use url::Url;

#[derive(Default, Deserialize)]
pub(crate) struct Request {
    id: Option<String>,
    url: Option<String>,
    path: Option<String>,
    params: Option<BTreeMap<String, Option<String>>>,
    expires_in: Option<i64>,
    expires_at: Option<i64>,
}

#[derive(Serialize)]
pub(crate) struct Grant {
    url: String,
    expires_at: i64,
    signature: String,
}

const TRANSFORMS:&str="auto ar aspect aspect-ratio b background background-color bg-color blur border border-color brightness bw caption canvas class colorize contrast crop disable dpr duotone effect emboss enable e edge f fit fl flip flop format frame gamma grayscale gravity greyscale g height hue improve invert metadata median negate normalize optimize opacity o oil orient pad padding padding-color pixelate posterize precrop preset q quality radius resize-filter rotate round saturation scale sharpen sepia t tc text text-opacity tf tg threshold tint tm to trim trim-color tw txt vignette watermark wm wm-color wm-font wm-gravity wm-margin wm-opacity wm-text wm-width w width x y";

pub(crate) fn transform_key(key: &str) -> bool {
    TRANSFORMS
        .split_ascii_whitespace()
        .any(|k| key.eq_ignore_ascii_case(k))
}

impl Request {
    fn expiry(&self, now: i64) -> i64 {
        const MAX: i64 = 30 * 86400;
        if let Some(at) = self.expires_at.filter(|v| *v > 0) {
            return at.min(now + MAX);
        }
        now + self.expires_in.filter(|v| *v > 0).unwrap_or(3600).min(MAX)
    }

    fn target(self, base: &str) -> Result<Url, &'static str> {
        let id = self.id.as_deref().unwrap_or_default().trim();
        let mut params: BTreeMap<_, _> = self
            .params
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| value.filter(|v| !v.trim().is_empty()).map(|v| (key, v)))
            .collect();
        let base = Url::parse(base).map_err(|_| "invalid cdn base url")?;
        let mut target = if !id.is_empty() {
            if id.contains(['/', '\\', '?', '#', '%']) || matches!(id, "." | "..") {
                return Err("file not found");
            }
            params.retain(|key, _| transform_key(key));
            if params.is_empty() {
                params.insert("t".into(), "f_webp".into());
            } else if !["format", "f", "t", "auto"]
                .iter()
                .any(|k| params.contains_key(*k))
            {
                params.insert("format".into(), "webp".into());
            }
            Url::parse(&format!(
                "{}/images/{id}",
                base.as_str().trim_end_matches('/')
            ))
            .map_err(|_| "invalid url")?
        } else {
            let raw = [self.url.as_deref(), self.path.as_deref()]
                .into_iter()
                .flatten()
                .map(str::trim)
                .find(|s| !s.is_empty())
                .ok_or("one of url, path, or id is required")?;
            let url = base.join(raw).map_err(|_| "invalid url")?;
            if url.host_str() != base.host_str() {
                return Err("signed urls must use the cdn host");
            }
            url
        };
        let mut query: Vec<_> = target
            .query_pairs()
            .filter(|(k, _)| !params.contains_key(k.as_ref()))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        query.extend(params);
        target.query_pairs_mut().clear().extend_pairs(query);
        Ok(target)
    }
}

fn collect_ids(url: &Url, ids: &mut BTreeSet<String>) -> Result<(), &'static str> {
    let path = percent_encoding::percent_decode_str(url.path())
        .decode_utf8()
        .map_err(|_| "invalid url")?;
    let parts: Vec<_> = path.split('/').filter(|p| !p.is_empty()).collect();
    for pair in parts.windows(2) {
        let id = match pair[0] {
            "images" | "files" | "transformed" => pair[1],
            "originals" => pair[1].split('.').next().unwrap_or_default(),
            _ => continue,
        };
        if !id.is_empty() {
            ids.insert(id.into());
        }
    }
    Ok(())
}

impl Delivery {
    pub(crate) async fn sign(
        &self,
        caller: Writer,
        request: Request,
    ) -> Result<Grant, &'static str> {
        let expires_at = request.expiry(chrono::Utc::now().timestamp());
        let target = request.target(&self.base_url)?;
        // Authorize the effective target after merging query overrides.
        let mut ids = BTreeSet::new();
        collect_ids(&target, &mut ids)?;
        for (key, value) in target.query_pairs() {
            match key.as_ref() {
                "id" if !value.trim().is_empty() => {
                    ids.insert(value.trim().to_owned());
                }
                "url" => {
                    if matches!(caller, Writer::Tenant(_)) && target.path() == "/upload" {
                        match crate::purge::target(value.trim(), &self.base_url, "")
                            .map_err(|_| "invalid url")?
                        {
                            crate::purge::Target::Storage(key) => {
                                let parts = key.split('/').collect::<Vec<_>>();
                                let (["originals", name] | ["transformed", name, _]) =
                                    parts.as_slice()
                                else {
                                    return Err("file not found");
                                };
                                ids.insert(name.split('.').next().unwrap_or_default().to_owned());
                            }
                            crate::purge::Target::File(id) => {
                                ids.insert(id);
                            }
                            crate::purge::Target::Remote(_) => {}
                        }
                    }
                    collect_ids(&target.join(&value).map_err(|_| "invalid url")?, &mut ids)?;
                }
                _ => {}
            }
        }
        for id in ids {
            self.catalog
                .file(caller.read(), &id)
                .await
                .ok()
                .flatten()
                .ok_or("file not found")?;
        }
        grant(target, expires_at, &self.secret)
    }
}

fn grant(mut url: Url, expires_at: i64, secret: &str) -> Result<Grant, &'static str> {
    let path = percent_encoding::percent_decode_str(url.path())
        .decode_utf8()
        .map_err(|_| "invalid url")?;
    let mut pairs: Vec<_> = url
        .query_pairs()
        .filter(|(k, _)| k != "sig" && k != "expires")
        .collect();
    pairs.push(("expires".into(), expires_at.to_string().into()));
    let signature = signature(secret, &path, pairs.clone());
    pairs.push(("sig".into(), signature.as_str().into()));
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let query = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", escape(k), escape(v)))
        .collect::<Vec<_>>()
        .join("&");
    url.set_query(Some(&query));
    Ok(Grant {
        url: url.into(),
        expires_at,
        signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_validate_preserves_duplicates_and_replaces_stale_credentials() {
        let url = Url::parse("https://cdn.test/files/a?x=z&x=a&expires=1&sig=old").unwrap();
        let grant = grant(url, 321, "test-key").unwrap();
        let result = Url::parse(&grant.url).unwrap();
        let raw = result.query().unwrap();
        assert!(raw.ends_with("x=z&x=a"));
        assert_eq!(
            crate::domain::signed("test-key", result.path(), raw, 321),
            Ok(true)
        );
        assert!(crate::domain::signed("test-key", result.path(), raw, 322).is_err());
    }

    #[test]
    fn refuses_external_hosts_and_limits_expiry() {
        let request = Request {
            path: Some("//other.test/files/a".into()),
            expires_in: Some(i64::MAX),
            ..Default::default()
        };
        assert_eq!(request.expiry(100), 100 + 30 * 86400);
        assert!(request.target("https://cdn.test").is_err());
    }
}

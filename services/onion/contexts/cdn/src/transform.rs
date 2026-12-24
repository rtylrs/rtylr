use crate::{
    domain::{cache_key, presets},
    signing::transform_key,
};
use std::collections::BTreeMap;

mod chain;
mod limits;

#[derive(Clone, Default)]
pub struct Query(pub BTreeMap<String, Vec<String>>);
impl Query {
    pub fn filtered(&self) -> Self {
        let mut params = self.clone();
        params.0.retain(|key, values| {
            values.retain(|v| !v.trim().is_empty());
            !values.is_empty() && transform_key(key)
        });
        params
    }
    pub fn set(&mut self, key: &str, value: &str) {
        self.0.insert(key.into(), vec![value.into()]);
    }
    pub fn encoded(&self) -> String {
        use crate::domain::escape;
        self.0
            .iter()
            .flat_map(|(k, values)| {
                values
                    .iter()
                    .map(move |v| format!("{}={}", escape(k), escape(v)))
            })
            .collect::<Vec<_>>()
            .join("&")
    }
    pub fn parse(raw: &str) -> Self {
        let mut out = Self::default();
        for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
            out.0
                .entry(key.into_owned())
                .or_default()
                .push(value.into_owned());
        }
        out
    }
    pub fn get(&self, key: &str) -> &str {
        self.0
            .get(key)
            .and_then(|values| values.first())
            .map(String::as_str)
            .unwrap_or_default()
    }
    fn first(&self, keys: &[&str]) -> &str {
        keys.iter()
            .map(|k| self.get(k).trim())
            .find(|s| !s.is_empty())
            .unwrap_or_default()
    }
    fn dimension(&self, keys: &[&str]) -> Result<i64, String> {
        for key in keys {
            let value = self.get(key).trim();
            if value.is_empty() {
                continue;
            }
            let n = value
                .parse::<i64>()
                .map_err(|_| format!("invalid {key}: {value}"))?;
            if n < 0 {
                return Err(format!("{key} must not be negative"));
            }
            return Ok(n);
        }
        Ok(0)
    }
}

#[derive(Debug)]
pub struct Transform {
    pub width: i64,
    pub height: i64,
    pub fit: String,
    pub format: String,
    pub quality: i64,
    pub chain: String,
    pub vary: bool,
    pub explicit: bool,
}

fn negotiate(accept: &str) -> Option<&'static str> {
    let mut weights = [0.0f64; 2];
    for item in accept.split(',') {
        let mut parts = item.split(';');
        let i = match parts.next()?.trim().to_ascii_lowercase().as_str() {
            "image/avif" => 0,
            "image/webp" => 1,
            _ => continue,
        };
        let q = parts
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("q"))
            .map(|(_, v)| v.trim().parse::<f64>().unwrap_or_default())
            .unwrap_or(1.0);
        if (0.0..=1.0).contains(&q) {
            weights[i] = weights[i].max(q)
        }
    }
    if weights[0] > 0.0 && weights[0] >= weights[1] {
        Some("avif")
    } else if weights[1] > 0.0 {
        Some("webp")
    } else {
        None
    }
}

fn format_name(raw: &str, accept: &str, vary: &mut bool) -> Result<String, String> {
    Ok(match raw.trim().to_ascii_lowercase().as_str() {
        "auto" => {
            *vary = true;
            negotiate(accept).unwrap_or("webp")
        }
        "jpg" | "jpeg" | "bjpg" | "bjpeg" | "pjpg" | "pjpeg" => "jpeg",
        "png" | "png8" => "png",
        "webp" | "webply" | "webpll" | "" => "webp",
        value @ ("tiff" | "tif" | "gif" | "avif") => value,
        _ => return Err(format!("unsupported format: {raw}")),
    }
    .to_owned())
}

fn quality(value: &str) -> Option<i64> {
    let lower = value.trim().to_ascii_lowercase();
    match lower.strip_prefix("q_").unwrap_or(&lower) {
        "auto" | "auto:good" => Some(85),
        "auto:best" => Some(92),
        "auto:eco" => Some(75),
        "auto:low" => Some(60),
        _ => value.parse().ok(),
    }
}

impl Transform {
    pub fn parse(query: &Query, accept: &str, full: bool) -> Result<Option<Self>, String> {
        Self::parse_with_negotiation(query, accept, full, true)
    }
    pub fn parse_with_negotiation(
        query: &Query,
        accept: &str,
        full: bool,
        negotiate_default: bool,
    ) -> Result<Option<Self>, String> {
        let mut raw = query.first(&["format", "f"]);
        if matches!(raw.to_ascii_lowercase().as_str(), "original" | "source") {
            return Ok(None);
        }
        let explicit = query.0.keys().any(|k| transform_key(k));
        let mut vary = false;
        if raw.is_empty() {
            let auto = query.get("auto").trim().to_ascii_lowercase();
            if matches!(auto.as_str(), "true" | "1" | "on")
                || auto.split([',', ' ']).any(|v| matches!(v, "avif" | "webp"))
                || (negotiate_default && negotiate(accept).is_some())
            {
                raw = "auto"
            }
        }
        let mut format = format_name(raw, accept, &mut vary)?;
        let raw_q = query.first(&["quality", "q"]);
        let mut q = if raw_q.is_empty() {
            85
        } else {
            quality(raw_q).ok_or_else(|| format!("invalid quality: {raw_q}"))?
        };
        if !(1..=100).contains(&q) {
            return Err("quality must be between 1 and 100".into());
        }
        let mut width = query.dimension(&["width", "w"])?;
        let mut height = query.dimension(&["height", "h"])?;
        let ratio = query.first(&["aspect-ratio", "aspect", "ar"]);
        if !ratio.is_empty() {
            if width == 0 && height == 0 {
                return Err("aspect ratio requires width or height".into());
            }
            (width, height) = chain::ratio(ratio, width, height)?;
        }
        let raw_dpr = query.get("dpr").trim();
        if !raw_dpr.is_empty() {
            let dpr = if raw_dpr.eq_ignore_ascii_case("auto") {
                2.0
            } else {
                raw_dpr
                    .parse::<f64>()
                    .map_err(|_| format!("invalid dpr: {raw_dpr}"))?
            };
            if !(1.0..=10.0).contains(&dpr) {
                return Err("dpr must be between 1 and 10".into());
            }
            width = (width as f64 * dpr).round() as i64;
            height = (height as f64 * dpr).round() as i64;
        }
        let fit = match query.get("fit").trim().to_ascii_lowercase().as_str() {
            "inside" | "contain" => "contain".into(),
            "outside" | "limit" => "limit".into(),
            v @ ("bounds" | "crop" | "fill" | "pad" | "scale") => v.to_owned(),
            _ => "cover".to_owned(),
        };
        let class = query.first(&["class", "preset"]);
        let mut steps = Vec::new();
        if !class.is_empty() {
            let preset = presets()
                .get(class.to_ascii_lowercase().as_str())
                .copied()
                .ok_or_else(|| format!("unknown image class: {class}"))?;
            steps.push(preset.to_owned());
        }
        let direct = query.get("t").trim().trim_matches(['/', ' ']);
        if !direct.is_empty() {
            steps.push(direct.to_owned())
        }
        chain::append(query, &mut steps, &mut width, &mut height, &fit)?;
        let mut chain = steps.join("/");
        let mut chain_format = "";
        let mut chain_quality = 0;
        for token in chain.split(['/', ',']) {
            if let Some(value) = token.strip_prefix("f_") {
                chain_format = value
            }
            if let Some(value) = token.strip_prefix("q_").and_then(quality) {
                chain_quality = value
            }
        }
        if chain_quality > 0 {
            q = chain_quality
        }
        if !chain_format.is_empty() {
            if !matches!(chain_format, "source" | "original") {
                format = format_name(chain_format, accept, &mut vary)?;
            }
        } else if !chain.is_empty() || width > 0 || height > 0 || full || explicit {
            if !chain.is_empty() {
                chain.push('/')
            }
            chain.push_str(&format!("f_{format}"));
        }
        limits::validate(width, height, q, &chain)?;
        Ok(Some(Self {
            width,
            height,
            fit,
            format,
            quality: q,
            chain,
            vary,
            explicit,
        }))
    }

    pub fn key(&self, id: &str) -> String {
        cache_key(&[
            id,
            &self.width.to_string(),
            &self.height.to_string(),
            &self.fit,
            &self.format,
            &self.quality.to_string(),
            &self.chain,
        ])
    }
    pub fn extension(&self) -> &str {
        match self.format.as_str() {
            "jpeg" => "jpg",
            "tif" => "tiff",
            other => other,
        }
    }
    pub fn mime(&self) -> String {
        format!(
            "image/{}",
            if self.format == "tif" {
                "tiff"
            } else {
                &self.format
            }
        )
    }
}

use axum::body::Bytes;
use base64::{engine::general_purpose::STANDARD, Engine};
use onion_platform::config::{env_or_default, env_trimmed};
use std::{io::Cursor, time::Duration};

enum Provider {
    Disabled,
    Local,
    Remote {
        key: String,
        endpoint: String,
        client: reqwest::Client,
    },
}

pub struct Moderator {
    provider: Provider,
    fail_closed: bool,
    slots: tokio::sync::Semaphore,
}

impl Moderator {
    pub fn from_env() -> Self {
        let key = env_trimmed("OPENAI_API_KEY");
        let provider = if env_trimmed("CDN_MODERATION_ENABLED").eq_ignore_ascii_case("false") {
            Provider::Disabled
        } else {
            match env_or_default("CDN_MODERATION_PROVIDER", "openai")
                .to_ascii_lowercase()
                .as_str()
            {
                "openai" if !key.is_empty() => Provider::Remote {
                    key,
                    client: reqwest::Client::new(),
                    endpoint: format!(
                        "{}/moderations",
                        env_or_default("OPENAI_BASE_URL", "https://api.openai.com/v1")
                            .trim_end_matches('/')
                    ),
                },
                "openai" | "local" => Provider::Local,
                _ => Provider::Disabled,
            }
        };
        Self {
            provider,
            fail_closed: env_trimmed("CDN_MODERATION_FAIL_CLOSED").eq_ignore_ascii_case("true"),
            slots: tokio::sync::Semaphore::new(1),
        }
    }

    pub async fn blocked(&self, mime: &str, data: &Bytes) -> bool {
        if !mime.starts_with("image/") || data.len() > 8 << 20 {
            return false;
        }
        let outcome = match &self.provider {
            Provider::Disabled => return false,
            Provider::Local => {
                let Ok(_slot) = self.slots.acquire().await else {
                    return self.fail_closed;
                };
                let data = data.clone();
                tokio::task::spawn_blocking(move || local(&data))
                    .await
                    .ok()
                    .flatten()
            }
            Provider::Remote {
                key,
                endpoint,
                client,
            } => {
                let payload = serde_json::json!({"model":"omni-moderation-latest","input":[{"type":"image_url","image_url":{"url":format!("data:{mime};base64,{}",STANDARD.encode(data))}}]});
                async {
                    let response = client
                        .post(endpoint)
                        .bearer_auth(key)
                        .timeout(Duration::from_secs(30))
                        .json(&payload)
                        .send()
                        .await
                        .ok()?
                        .error_for_status()
                        .ok()?
                        .json::<serde_json::Value>()
                        .await
                        .ok()?;
                    let flags = response.pointer("/results/0/categories")?;
                    Some(flags["sexual"].as_bool()? || flags["sexual/minors"].as_bool()?)
                }
                .await
            }
        };
        outcome.unwrap_or_else(|| {
            eprintln!(
                "CDN moderation unavailable; fail_closed={}",
                self.fail_closed
            );
            self.fail_closed
        })
    }
}

fn local(bytes: &[u8]) -> Option<bool> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 24_000_000 {
        return None;
    }
    let mut jpeg = Vec::new();
    {
        let decoded = image::load_from_memory(bytes).ok()?.into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode_image(&decoded)
            .ok()?;
    }
    let image = image::load_from_memory(&jpeg).ok()?.into_rgb8();
    Some(classify(&image))
}

// Region thresholds and color tests adapted from go-nude v0.0.1 (see go-nude-LICENSE.txt).
fn skin([r, g, b]: [u8; 3]) -> bool {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let sum = r + g + b;
    let hue = 60.0 * (g - b) / (max - min);
    let saturation = 1.0 - 3.0 * (min / sum);
    (r > 95.0 && g > 40.0 && g < 100.0 && b > 20.0 && r - g > 15.0 && r > b)
        || ((r / sum) / (g / sum) > 1.185
            && r * b / (sum * sum) > 0.107
            && r * g / (sum * sum) > 0.112)
        || (max == r && hue > 0.0 && hue < 35.0 && saturation > 0.23 && saturation < 0.68)
}

fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_checks_decoding_and_connected_regions() {
        assert_eq!(local(b"invalid"), None);
        let mut image = image::RgbImage::new(100, 100);
        assert!(!classify(&image));
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            if (10..90).contains(&x)
                && ((5..35).contains(&y) || (45..55).contains(&y) || (65..75).contains(&y))
            {
                *pixel = image::Rgb([180, 80, 50]);
            }
        }
        assert!(classify(&image));
    }

    #[tokio::test]
    async fn configured_failure_policy_applies_to_unreadable_images_only() {
        let mut moderator = Moderator {
            provider: Provider::Local,
            fail_closed: true,
            slots: tokio::sync::Semaphore::new(1),
        };
        let data = Bytes::from_static(b"invalid");
        assert!(moderator.blocked("image/png", &data).await);
        assert!(!moderator.blocked("text/plain", &data).await);
        moderator.fail_closed = false;
        assert!(!moderator.blocked("image/png", &data).await);
    }
}

fn classify(image: &image::RgbImage) -> bool {
    let width = image.width() as usize;
    let mut labels = vec![0; width + 2];
    let mut parents = vec![0];
    let mut counts = vec![0u32];
    let mut last = (0, 0);
    for (i, pixel) in image.pixels().enumerate() {
        let mut label = 0;
        if skin(pixel.0) {
            for distance in [1, width + 1, width, width - 1] {
                if distance == 0 || distance > i {
                    continue;
                }
                let neighbor = labels[(i - distance) % labels.len()];
                if neighbor == 0 {
                    continue;
                }
                if label != 0 && label != neighbor && last.0 != label && last.1 != neighbor {
                    let from = root(&mut parents, label);
                    let to = root(&mut parents, neighbor);
                    parents[from] = to;
                    last = (label, neighbor);
                }
                label = neighbor;
            }
            if label == 0 {
                label = parents.len();
                parents.push(label);
                counts.push(0);
            }
            counts[label] += 1;
        }
        labels[i % (width + 2)] = label;
    }
    for i in 1..counts.len() {
        let owner = root(&mut parents, i);
        if i != owner {
            counts[owner] += counts[i];
            counts[i] = 0;
        }
    }
    counts.retain(|&size| size > 30);
    let total = counts.iter().sum::<u32>() as u64;
    (3..=60).contains(&counts.len())
        && total * 100 >= u64::from(image.width()) * u64::from(image.height()) * 15
        && u64::from(counts.into_iter().max().unwrap_or_default()) * 100 >= total * 45
}

//! Calls this module makes beyond a single generated-client method: the
//! uncontracted orders list, the CDN upload, and the business/branch lookup
//! the menu screens share.

use crate::logic::slugify;
use crate::order_model::{parse_page, OrdersPage, PAGE_SIZE};
use rtylr_api::contracts::hub::business::v1::{BusinessServiceClient, LookupBusinessBySlugQuery};
use rtylr_api::contracts::hub::config::v1::ConfigServiceClient;
use rtylr_api::contracts::pos::location::v1::LocationServiceClient;
use rtylr_api::{ApiError, Body, Client, Method};
use std::path::Path;
use std::time::Duration;

/// `GET /pos/orders?page=&page_size=`: the compat route the web's `useOrders`
/// reads. Its contract (`pos::compat::v1::list_orders`) declares no query, so
/// paging goes through `send_json` here.
pub fn list_orders(c: &Client, page: i64) -> Result<OrdersPage, ApiError> {
    let page = page.max(1);
    let query = [
        ("page", page.to_string()),
        ("page_size", PAGE_SIZE.to_string()),
    ];
    let body: serde_json::Value = c.send_json(Method::Get, "/pos/orders", &query, Body::None)?;
    parse_page(&body, page, PAGE_SIZE)
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}

fn multipart(boundary: &str, file_name: &str, mime: &str, bytes: &[u8]) -> Vec<u8> {
    let safe_name: String = file_name
        .chars()
        .filter(|c| *c != '"' && *c != '\r' && *c != '\n')
        .collect();
    let mut body = Vec::with_capacity(bytes.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\nContent-Type: {mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(
        format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"visibility\"\r\n\r\npublic\r\n--{boundary}--\r\n")
            .as_bytes(),
    );
    body
}

/// `uploadAsset(file, { visibility: 'public' })`: a multipart POST to the
/// CDN's `/upload` (the API origin by default), returning the file URL.
pub fn upload_public_image(c: &Client, path: &Path) -> Result<String, ApiError> {
    let token = c.tokens().map(|t| t.access).ok_or(ApiError::SessionEnded)?;
    let bytes = std::fs::read(path).map_err(|e| ApiError::Http {
        status: 0,
        message: Some(e.to_string()),
    })?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload");
    let boundary = format!("rtylr-{}", crate::logic::random_suffix());
    let body = multipart(&boundary, file_name, mime_for(path), &bytes);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let mut resp = agent
        .post(&format!("{}/upload", c.base_url()))
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..])
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| ApiError::Network(e.to_string()))?;
    if !(200..300).contains(&status) {
        let message = Some(text.trim().to_string())
            .filter(|m| !m.is_empty())
            .or(Some(format!("Upload failed ({status})")));
        return Err(if status == 401 {
            ApiError::SessionEnded
        } else {
            ApiError::Http { status, message }
        });
    }
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| ApiError::Decode(format!("/upload: {e}")))?;
    value
        .get("url")
        .and_then(|u| u.as_str())
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ApiError::Decode("/upload: missing url".into()))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Business {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub address: String,
    pub phone: String,
    pub logo_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub address: String,
}

/// What every menu screen needs about the business. `business` fails on its
/// own so a missing config doesn't hide the branch list.
#[derive(Debug, Clone)]
pub struct MenuContext {
    pub business: Result<Business, ApiError>,
    pub branches: Vec<Branch>,
}

impl MenuContext {
    pub fn slug(&self) -> &str {
        self.business.as_ref().map(|b| b.slug.trim()).unwrap_or("")
    }

    pub fn branch(&self, id: i64) -> Option<&Branch> {
        self.branches.iter().find(|b| b.id == id)
    }
}

/// `useMenuBranches`: the public locations behind the business slug (the
/// ids the storefront and QR codes use), else the POS locations.
pub fn load_branches(c: &Client, slug: &str) -> Result<Vec<Branch>, ApiError> {
    let slug = slug.trim().to_lowercase();
    if !slug.is_empty() {
        let query = LookupBusinessBySlugQuery { slug: Some(slug) };
        if let Ok(res) = BusinessServiceClient(c).lookup_business_by_slug(&query) {
            let branches: Vec<Branch> = res
                .locations
                .into_iter()
                .map(|l| Branch {
                    id: l.id.get(),
                    name: l.name,
                    slug: l.slug,
                    address: l.address,
                })
                .filter(|b| b.id > 0 && !b.slug.is_empty())
                .collect();
            if !branches.is_empty() {
                return Ok(branches);
            }
        }
    }
    let res = LocationServiceClient(c).list_locations()?;
    Ok(res
        .locations
        .into_iter()
        .map(|l| Branch {
            id: l.id.get(),
            slug: slugify(&l.name),
            name: l.name,
            address: String::new(),
        })
        .collect())
}

pub fn load_context(c: &Client, business_id: i64) -> Result<MenuContext, ApiError> {
    let business = ConfigServiceClient(c).get_config().map(|r| Business {
        id: if r.business.id.get() > 0 {
            r.business.id.get()
        } else {
            business_id
        },
        slug: r.business.slug.trim().to_string(),
        name: r.business.name,
        address: r.business.address,
        phone: r.business.phone,
        logo_url: r.business.logo_url,
    });
    let slug = business
        .as_ref()
        .map(|b| b.slug.clone())
        .unwrap_or_default();
    let branches = load_branches(c, &slug)?;
    Ok(MenuContext { business, branches })
}

#[cfg(test)]
mod tests {
    use super::multipart;

    #[test]
    fn multipart_body_has_file_and_visibility() {
        let body = String::from_utf8(multipart("b1", "a\"b.png", "image/png", b"DATA")).unwrap();
        assert!(body.starts_with(
            "--b1\r\nContent-Disposition: form-data; name=\"file\"; filename=\"ab.png\""
        ));
        assert!(body.contains("\r\n\r\nDATA\r\n--b1\r\n"));
        assert!(body.contains("name=\"visibility\"\r\n\r\npublic\r\n--b1--\r\n"));
    }
}

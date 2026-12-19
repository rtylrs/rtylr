use reqwest::{header, Client, Method, StatusCode};
use std::{net::IpAddr, time::Duration};
use url::Url;

pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !v.is_loopback()
                && !v.is_private()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_broadcast()
                && !v.is_link_local()
                && v.octets()[0] != 0
                && v.octets()[0] < 240
                && !(v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]))
        }
        IpAddr::V6(v) => {
            v.to_ipv4_mapped().is_none()
                && (v.segments()[0] & 0xe000) == 0x2000
                && v.segments()[0] != 0x2002
        }
    }
}

pub struct Remote {
    pub headers: header::HeaderMap,
    pub size: i64,
    pub data: Vec<u8>,
    pub unchanged: bool,
}

pub enum Failure {
    Unavailable,
    TooLarge,
}

pub async fn fetch(
    raw: &str,
    head: bool,
    conditional: Option<&header::HeaderMap>,
    max: usize,
) -> Result<Remote, Failure> {
    retrieve(raw, head, conditional, max, None).await
}
pub async fn preview(raw: &str, github: bool) -> Option<Vec<u8>> {
    let remote = tokio::time::timeout(
        Duration::from_secs(5),
        retrieve(raw, false, None, 256 << 10, Some(github)),
    )
    .await
    .ok()?
    .ok()?;
    if !github
        && !remote
            .headers
            .get(header::CONTENT_TYPE)?
            .to_str()
            .ok()?
            .contains("html")
    {
        return None;
    }
    Some(remote.data)
}
async fn retrieve(
    raw: &str,
    head: bool,
    conditional: Option<&header::HeaderMap>,
    max: usize,
    preview: Option<bool>,
) -> Result<Remote, Failure> {
    use Failure::*;
    let mut url = Url::parse(raw).map_err(|_| Unavailable)?;
    for _ in 0..3 {
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Unavailable);
        }
        let host = url.host_str().ok_or(Unavailable)?.trim_matches(['[', ']']);
        let port = url.port_or_known_default().ok_or(Unavailable)?;
        if preview.is_some() && !matches!(port, 80 | 443) {
            return Err(Unavailable);
        }
        let address = tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| Unavailable)?
            .find(|addr| public(addr.ip()))
            .ok_or(Unavailable)?;
        // Bind every hop to the address we checked. No implicit proxy or redirect may resolve it again.
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(host, address)
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| Unavailable)?;
        let request = client.request(if head { Method::HEAD } else { Method::GET }, url.clone());
        let mut request = match preview {
            Some(true) => request
                .header(header::ACCEPT, "application/vnd.github+json")
                .header(header::USER_AGENT, "rtylr-flow-links"),
            Some(false) => request
                .header(header::ACCEPT, "text/html,application/xhtml+xml")
                .header(
                    header::USER_AGENT,
                    "Mozilla/5.0 (compatible; rtylr-flow-links)",
                ),
            None => request.header(header::ACCEPT, "image/avif,image/webp,image/*,*/*;q=0.8"),
        };
        if let Some(headers) = conditional {
            for name in [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE] {
                if let Some(value) = headers.get(&name) {
                    request = request.header(name, value);
                }
            }
        }
        let mut resp = request.send().await.map_err(|_| Unavailable)?;
        if matches!(resp.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            let location = resp
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or(Unavailable)?;
            url = url.join(location).map_err(|_| Unavailable)?;
            continue;
        }
        let mut remote = Remote {
            headers: resp.headers().clone(),
            size: resp
                .headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .unwrap_or(-1),
            data: Vec::new(),
            unchanged: resp.status() == StatusCode::NOT_MODIFIED,
        };
        if preview.is_some() && resp.status() != StatusCode::OK {
            return Err(Unavailable);
        }
        if remote.unchanged {
            return Ok(remote);
        }
        if !resp.status().is_success() {
            return Err(Unavailable);
        }
        if preview.is_none() && remote.size > max as i64 {
            return Err(TooLarge);
        }
        if !head {
            while let Some(chunk) = resp.chunk().await.map_err(|_| Unavailable)? {
                if preview.is_some() && chunk.len() >= max - remote.data.len() {
                    remote
                        .data
                        .extend_from_slice(&chunk[..max - remote.data.len()]);
                    break;
                }
                if chunk.len() > max - remote.data.len() {
                    return Err(TooLarge);
                }
                remote.data.extend_from_slice(&chunk);
            }
        }
        return Ok(remote);
    }
    Err(Unavailable)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_internal_and_mapped_destinations() {
        for addr in [
            "127.0.0.1",
            "169.254.169.254",
            "10.1.2.3",
            "172.16.2.2",
            "192.168.2.3",
            "::1",
            "::ffff:127.0.0.1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(!super::public(addr.parse().unwrap()));
        }
    }
}

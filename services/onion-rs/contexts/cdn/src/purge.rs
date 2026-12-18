use crate::{
    application::{Delivery, File, Writer},
    domain::cache_key,
};
use serde::Serialize;
use url::Url;

#[derive(Debug, PartialEq)]
pub enum Failure {
    Invalid,
    Missing,
    Internal,
}

#[derive(Serialize)]
pub struct Removed {
    scope: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    url: String,
    deleted_objects: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    deleted_rows: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Target {
    File(String),
    Storage(String),
    Remote(String),
}

pub(crate) fn target(raw: &str, base: &str, host: &str) -> Result<Target, &'static str> {
    if raw.is_empty() {
        return Err("missing url");
    }
    if raw.len() > 4096 {
        return Err("url is too long");
    }
    if raw.starts_with("//") {
        return Err("protocol-relative urls are not supported");
    }
    if raw.contains(['\r', '\n', '\0']) {
        return Err("invalid url");
    }
    let base = Url::parse(base).map_err(|_| "invalid url")?;
    let absolute = Url::parse(raw).is_ok();
    let url = base.join(raw).map_err(|_| "invalid url")?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("only http and https urls are supported");
    }
    let name = url.host_str().ok_or("missing url host")?;
    let local = Some(name) == base.host_str()
        || matches!(
            name,
            "cdn.voxire.com" | "cdn.voxire.dev" | "api.voxire.com" | "api.voxire.dev"
        )
        || host
            .split(':')
            .next()
            .is_some_and(|h| name.eq_ignore_ascii_case(h));
    if !local {
        if !url.username().is_empty() || url.password().is_some() {
            return Err("url credentials are not supported");
        }
        match url.host() {
            Some(url::Host::Ipv4(ip))
                if ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_link_local()
                    || ip.is_private()
                    || ip.is_multicast()
                    || ip.is_broadcast() =>
            {
                return Err("url host is not public")
            }
            Some(url::Host::Ipv6(ip))
                if ip.is_loopback()
                    || ip.is_unspecified()
                    || ip.is_unicast_link_local()
                    || ip.is_unique_local()
                    || ip.is_multicast()
                    || ip.to_ipv4_mapped().is_some() =>
            {
                return Err("url host is not public")
            }
            _ => {}
        }
        return Ok(Target::Remote(raw.into()));
    }
    let path = if absolute {
        url.path()
    } else {
        raw.split(['?', '#']).next().unwrap_or_default()
    };
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| "invalid url")?;
    let key = path.strip_prefix('/').unwrap_or(&path).trim();
    if path.starts_with("/upload") {
        return Err("nested upload urls are not supported");
    }
    if key.is_empty() {
        return Err("missing storage key");
    }
    if key.contains(['\\', '\0', '\r', '\n'])
        || key.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err("invalid storage key");
    }
    if let Some(id) = key
        .strip_prefix("files/")
        .or_else(|| key.strip_prefix("images/"))
    {
        if id.contains('/') {
            return Err("invalid storage key");
        }
        return Ok(Target::File(id.into()));
    }
    if !absolute
        && key.len() == 36
        && key.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Ok(Target::File(key.into()));
    }
    Ok(Target::Storage(key.into()))
}

impl Delivery {
    async fn owned(&self, caller: Writer, id: &str) -> Result<File, Failure> {
        self.catalog
            .file(caller.read(), id)
            .await
            .map_err(|_| Failure::Internal)?
            .filter(|file| caller.owns(file.business))
            .ok_or(Failure::Missing)
    }

    pub async fn purge_file(&self, caller: Writer, id: &str) -> Result<Removed, Failure> {
        let file = self.owned(caller, id).await?;
        let keys = self
            .catalog
            .variants(&file)
            .await
            .map_err(|_| Failure::Internal)?;
        let mut count = 0;
        if let Some(storage) = &self.storage {
            for key in keys {
                storage.delete(&key).await.map_err(|_| Failure::Internal)?;
                count += 1;
            }
        }
        let rows = self
            .catalog
            .remove_variants(&file)
            .await
            .map_err(|_| Failure::Internal)?;
        Ok(Removed {
            scope: "file",
            id: id.into(),
            url: String::new(),
            deleted_objects: count,
            deleted_rows: (rows > 0).then_some(rows),
        })
    }

    pub async fn purge_url(
        &self,
        caller: Writer,
        raw: &str,
        host: &str,
    ) -> Result<Removed, Failure> {
        let seed = match target(raw, &self.base_url, host).map_err(|_| Failure::Invalid)? {
            Target::File(id) => {
                let result = self.purge_file(caller, &id).await?;
                return Ok(Removed {
                    scope: "upload-url",
                    id: String::new(),
                    url: raw.into(),
                    deleted_objects: result.deleted_objects,
                    deleted_rows: None,
                });
            }
            Target::Storage(key) => {
                if matches!(caller, Writer::Tenant(_)) {
                    let parts: Vec<_> = key.split('/').collect();
                    if let ["originals", name] | ["transformed", name, _] = parts.as_slice() {
                        let id = name.split('.').next().unwrap_or_default();
                        self.owned(caller, id).await?;
                    }
                }
                format!("storage:{key}")
            }
            Target::Remote(url) => format!("remote:{url}"),
        };
        let prefix = format!(
            "upload-url-transformed/{}/",
            cache_key(&["upload-url-seed", &seed])
        );
        let deleted_objects = match &self.storage {
            Some(storage) => storage
                .delete_prefix(&prefix)
                .await
                .map_err(|_| Failure::Internal)?,
            None => 0,
        };
        Ok(Removed {
            scope: "upload-url",
            id: String::new(),
            url: raw.into(),
            deleted_objects,
            deleted_rows: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn purge_distinguishes_local_files_from_remote_cache_entries() {
        let parse = |raw| target(raw, "https://cdn.test", "cdn.test");
        assert_eq!(parse("/images/a?w=20"), Ok(Target::File("a".into())));
        assert_eq!(
            parse("https://other.test/images/a"),
            Ok(Target::Remote("https://other.test/images/a".into()))
        );
        for bad in [
            "/originals/../a",
            "//other.test/a",
            "http://127.0.0.1/a",
            "/upload?url=other",
        ] {
            assert!(parse(bad).is_err());
        }
    }
}

use crate::{
    application::{Delivery, File},
    domain::Access,
};
use axum::body::Bytes;
use serde::Serialize;
use std::time::Duration;

pub enum Failure {
    Failed,
    /// No type could be read from the bytes, or the type is not one the CDN
    /// stores. The client can say so, unlike a storage failure.
    Unsupported,
    Blocked,
    Unconfigured,
}

#[derive(Serialize)]
pub struct Uploaded {
    id: String,
    url: String,
    mime: String,
    size: i64,
    visibility: &'static str,
}

impl Delivery {
    pub async fn upload(
        &self,
        business: i64,
        name: String,
        declared: &str,
        data: Bytes,
        public: bool,
    ) -> Result<Uploaded, Failure> {
        let declared = declared.trim().to_ascii_lowercase();
        let (mime, extension) = file_type(&declared, &data)?;
        if self.moderator.blocked(mime, &data).await {
            return Err(Failure::Blocked);
        }
        let storage = self.storage.as_ref().ok_or(Failure::Unconfigured)?;
        let uuid = uuid::Uuid::new_v4().to_string();
        let file = File {
            business,
            key: format!("originals/{uuid}.{extension}"),
            uuid,
            name,
            mime: mime.into(),
            size: data.len() as i64,
            created: None,
        };
        let result = async {
            storage.upload(&file.key, mime, data).await.ok()?;
            self.catalog.insert(&file, public).await.ok()?;
            self.catalog
                .file(Access::PublicOrTenant(Some(business)), &file.uuid)
                .await
                .ok()
                .flatten()
                .filter(|row| row.business == business)
        }
        .await;
        let Some(row) = result else {
            if !matches!(
                tokio::time::timeout(Duration::from_secs(5), storage.delete(&file.key)).await,
                Ok(Ok(()))
            ) {
                eprintln!("CDN upload cleanup failed");
            }
            return Err(Failure::Failed);
        };
        Ok(Uploaded {
            url: format!("{}/files/{}", self.base_url, row.uuid),
            id: row.uuid,
            mime: row.mime,
            size: row.size,
            visibility: if public { "public" } else { "private" },
        })
    }
}

/// The stored type and extension of an upload, read from its first bytes.
pub(crate) fn file_type<'a>(declared: &'a str, data: &[u8]) -> Result<(&'a str, &'a str), Failure> {
    let mime = detect(declared, &data[..data.len().min(512)]).ok_or(Failure::Unsupported)?;
    let extension = extension(mime).ok_or(Failure::Unsupported)?;
    Ok((mime, extension))
}

pub(crate) fn extension(mime: &str) -> Option<&str> {
    Some(match mime {
        "image/jpeg" => "jpg",
        "video/quicktime" => "mov",
        "application/pdf" => "pdf",
        "application/msword" => "doc",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "text/csv" => "csv",
        "text/plain" => "txt",
        _ if crate::domain::VIDEO_TYPES.contains(&mime) => mime.strip_prefix("video/")?,
        _ => mime
            .strip_prefix("image/")
            .filter(|v| crate::domain::INPUTS.contains(v))?,
    })
}

pub(crate) fn detect<'a>(declared: &'a str, b: &[u8]) -> Option<&'a str> {
    let text = b.trim_ascii_start();
    for tag in [
        "<!DOCTYPE HTML",
        "<HTML",
        "<HEAD",
        "<SCRIPT",
        "<IFRAME",
        "<H1",
        "<DIV",
        "<FONT",
        "<TABLE",
        "<A",
        "<STYLE",
        "<TITLE",
        "<B",
        "<BODY",
        "<BR",
        "<P",
        "<!--",
    ] {
        if text
            .get(..tag.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(tag.as_bytes()))
            && matches!(text.get(tag.len()), Some(b' ' | b'>'))
        {
            return None;
        }
    }
    if text.starts_with(b"<?xml") {
        return None;
    }
    for (prefix, mime) in [
        (b"%PDF-".as_slice(), "application/pdf"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"\x1a\x45\xdf\xa3", "video/webm"),
    ] {
        if b.starts_with(prefix) {
            return Some(mime);
        }
    }
    if b.starts_with(b"RIFF") && b.get(8..14) == Some(b"WEBPVP") {
        return Some("image/webp");
    }
    if b.get(4..8) == Some(b"ftyp") {
        let size = u32::from_be_bytes(b[..4].try_into().ok()?) as usize;
        if size >= 12
            && size <= b.len()
            && size % 4 == 0
            && b[8..size]
                .chunks_exact(4)
                .enumerate()
                .any(|(i, c)| i != 1 && c.starts_with(b"mp4"))
        {
            return Some("video/mp4");
        }
    }
    if b.starts_with(b"PK\x03\x04") {
        return declared.contains("officedocument").then_some(declared);
    }
    if [
        b"BM".as_slice(),
        b"%!PS-Adobe-",
        b"ID3",
        b"OggS\0",
        b"MThd\0\0\0\x06",
        b"\0\0\x01\0",
        b"\0\0\x02\0",
        b"\0\x01\0\0",
        b"OTTO",
        b"ttcf",
        b"wOFF",
        b"wOF2",
        b"\x1f\x8b\x08",
        b"Rar!\x1a\x07",
        b"\0asm",
    ]
    .iter()
    .any(|p| b.starts_with(p))
        || b.get(34..36) == Some(b"LP")
        || (b.starts_with(b"RIFF") && matches!(b.get(8..12), Some(b"AVI " | b"WAVE")))
        || (b.starts_with(b"FORM") && b.get(8..12) == Some(b"AIFF"))
    {
        return None;
    }
    let bom = b.len() >= 4
        && (b.starts_with(b"\xfe\xff")
            || b.starts_with(b"\xff\xfe")
            || b.starts_with(b"\xef\xbb\xbf"));
    if !bom && text.iter().any(|v| matches!(v,0..=8|11|14..=26|28..=31)) {
        return Some(declared);
    }
    Some(if declared == "text/csv" {
        "text/csv"
    } else {
        "text/plain"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declared_image_cannot_override_detected_content() {
        assert_eq!(detect("image/jpeg", b" <ScRiPt>alert(1)</script>"), None);
        assert_eq!(detect("image/png", b"%PDF-1.5"), Some("application/pdf"));
        assert_eq!(detect("image/png", b"PK\x03\x04"), None);
        assert_eq!(detect("text/csv", b"a,b\n1,2"), Some("text/csv"));
    }
}

#[cfg(test)]
mod file_type_tests {
    use super::{file_type, Failure};

    #[test]
    fn a_readable_image_has_a_type() {
        assert!(matches!(
            file_type("image/png", b"\x89PNG\r\n\x1a\nrest"),
            Ok(("image/png", "png"))
        ));
    }

    #[test]
    fn unreadable_or_unstored_files_are_unsupported_not_failed() {
        assert!(matches!(
            file_type("text/html", b"<html><body>hi</body></html>"),
            Err(Failure::Unsupported)
        ));
        assert!(matches!(
            file_type("application/x-msdownload", b"MZ\x90\x00binary"),
            Err(Failure::Unsupported)
        ));
    }
}

use crate::config::{env_or_default, env_trimmed};
use futures_util::TryStreamExt;
use object_store::{
    aws::{AmazonS3, AmazonS3Builder},
    path::Path,
    signer::Signer,
    Attribute, GetOptions, ObjectStore,
};
use std::io;
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub struct Storage(AmazonS3);

#[derive(Debug, Clone, Default)]
pub struct ObjectMetadata {
    pub content_type: String,
    pub size: i64,
}

impl Storage {
    pub fn from_env() -> Option<Self> {
        match Self::from_env_checked() {
            Ok(storage) => Some(storage),
            Err(error) => {
                if error != "s3 storage is not configured" {
                    eprintln!("object storage configuration failed");
                }
                None
            }
        }
    }

    pub fn from_env_checked() -> Result<Self, String> {
        let local = matches!(
            env_trimmed("FLOCI_ENABLED").to_ascii_lowercase().as_str(),
            "true" | "yes" | "1"
        );
        let (bucket, region, endpoint) = if local {
            (
                env_or_default("FLOCI_BUCKET", "onion-dev"),
                env_or_default("FLOCI_REGION", "us-east-1"),
                env_or_default("FLOCI_ENDPOINT", "http://localhost:4566"),
            )
        } else {
            (
                env_trimmed("S3_BUCKET_NAME"),
                env_or_default("S3_REGION", "eu-west-1"),
                env_trimmed("S3_ENDPOINT"),
            )
        };
        if bucket.is_empty() {
            return Err("s3 storage is not configured".into());
        }
        let mut builder = AmazonS3Builder::from_env()
            .with_bucket_name(bucket)
            .with_region(region);
        if !endpoint.is_empty() {
            builder = builder
                .with_allow_http(endpoint.starts_with("http://"))
                .with_endpoint(endpoint)
                .with_virtual_hosted_style_request(false);
        }
        builder
            .build()
            .map(Self)
            .map_err(|error| format!("object storage configuration failed: {error}"))
    }

    pub async fn metadata(&self, key: &str) -> io::Result<ObjectMetadata> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        let result = self
            .0
            .get_opts(
                &path,
                GetOptions {
                    head: true,
                    ..Default::default()
                },
            )
            .await
            .map_err(io::Error::other)?;
        let content_type = result
            .attributes
            .get(&Attribute::ContentType)
            .map(|value| value.as_ref().to_string())
            .unwrap_or_default();
        Ok(ObjectMetadata {
            content_type,
            size: result.meta.size as i64,
        })
    }

    pub async fn presign_upload(
        &self,
        key: &str,
        _content_type: &str,
        _content_length: i64,
        expires_in: Duration,
    ) -> io::Result<String> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        let url = Signer::signed_url(&self.0, reqwest::Method::PUT, &path, expires_in)
            .await
            .map_err(io::Error::other)?;
        Ok(url.to_string())
    }

    pub async fn presign_download(&self, key: &str, expires_in: Duration) -> io::Result<String> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        let url = Signer::signed_url(&self.0, reqwest::Method::GET, &path, expires_in)
            .await
            .map_err(io::Error::other)?;
        Ok(url.to_string())
    }

    pub async fn get(&self, key: &str) -> io::Result<object_store::GetResult> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        self.0.get(&path).await.map_err(io::Error::other)
    }

    pub async fn upload(&self, key: &str, mime: &str, data: axum::body::Bytes) -> io::Result<()> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        let mut options = object_store::PutOptions::default();
        options
            .attributes
            .insert(object_store::Attribute::ContentType, mime.to_owned().into());
        self.0
            .put_opts(&path, data.into(), options)
            .await
            .map_err(io::Error::other)?;
        Ok(())
    }

    pub async fn delete(&self, key: &str) -> io::Result<()> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        self.0.delete(&path).await.map_err(io::Error::other)
    }

    pub async fn delete_prefix(&self, prefix: &str) -> io::Result<u64> {
        let prefix = Path::parse(prefix).map_err(io::Error::other)?;
        if prefix.as_ref().is_empty() {
            return Err(io::Error::other("empty deletion prefix"));
        }
        let mut objects = self.0.list(Some(&prefix));
        let mut count = 0;
        while let Some(object) = objects.try_next().await.map_err(io::Error::other)? {
            self.0
                .delete(&object.location)
                .await
                .map_err(io::Error::other)?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn download(
        &self,
        key: &str,
        writer: &mut (impl AsyncWrite + Unpin),
    ) -> io::Result<()> {
        let mut stream = self.get(key).await?.into_stream();
        while let Some(chunk) = stream.try_next().await.map_err(io::Error::other)? {
            writer.write_all(&chunk).await?;
        }
        writer.flush().await
    }
}

pub const MAX_RESUME_BYTES: i64 = 10 * 1024 * 1024;

pub fn allowed_resume_content_type(content_type: &str) -> bool {
    matches!(
        content_type,
        "application/pdf"
            | "application/msword"
            | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    )
}

pub fn sanitize_object_key(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let mut out = String::with_capacity(lower.len());
    for ch in lower.chars() {
        match ch {
            'a'..='z' | '0'..='9' | '.' | '-' | '_' => out.push(ch),
            ' ' => out.push('-'),
            _ => {}
        }
    }
    if out.is_empty() {
        "file".to_string()
    } else {
        out
    }
}

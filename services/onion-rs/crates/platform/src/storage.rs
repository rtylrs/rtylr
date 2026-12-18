use crate::config::{env_or_default, env_trimmed};
use futures_util::TryStreamExt;
use object_store::{
    aws::{AmazonS3, AmazonS3Builder},
    path::Path,
    ObjectStore,
};
use std::io;
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub struct Storage(AmazonS3);

impl Storage {
    pub fn from_env() -> Option<Self> {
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
            return None;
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
        match builder.build() {
            Ok(store) => Some(Self(store)),
            Err(_) => {
                eprintln!("object storage configuration failed");
                None
            }
        }
    }

    pub async fn get(&self, key: &str) -> io::Result<object_store::GetResult> {
        let path = Path::parse(key).map_err(io::Error::other)?;
        self.0.get(&path).await.map_err(io::Error::other)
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

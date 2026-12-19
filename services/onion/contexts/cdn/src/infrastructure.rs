use crate::transform::Transform;
use crate::{
    application::{Analyzer, Catalog, File},
    domain::Access,
};
use onion_platform::{config::env_or_default, storage::Storage};
use sqlx::MySqlPool;
use std::{io, path::PathBuf};
use tokio::sync::Semaphore;

pub struct SqlCatalog(pub MySqlPool);

#[async_trait::async_trait]
impl Catalog for SqlCatalog {
    async fn lookup(&self, file: &File, key: &str) -> Result<Option<String>, String> {
        sqlx::query_scalar("SELECT t.storage_key FROM cdn_transformations t
            JOIN cdn_files f ON f.id=t.file_id WHERE f.business_id=? AND f.file_uuid=? AND t.cache_key=?")
            .bind(file.business).bind(&file.uuid).bind(key).fetch_optional(&self.0).await.map_err(|e|e.to_string())
    }
    async fn record(
        &self,
        file: &File,
        key: &str,
        path: &str,
        params: &Transform,
    ) -> Result<(), String> {
        if file.business <= 0 {
            return Err("missing file owner".into());
        }
        sqlx::query("INSERT IGNORE INTO cdn_transformations (file_id,cache_key,width,height,format,quality,fit,storage_key)
            SELECT f.id,?,?,?,?,?,?,? FROM cdn_files f WHERE f.file_uuid=? AND f.business_id=?")
            .bind(key).bind(params.width).bind(params.height).bind(&params.format).bind(params.quality).bind(&params.fit).bind(path)
            .bind(&file.uuid).bind(file.business).execute(&self.0).await.map_err(|e|e.to_string())?;
        Ok(())
    }
    async fn insert(&self, file: &File, public: bool) -> Result<(), String> {
        sqlx::query("INSERT INTO cdn_files (file_uuid,business_id,is_public,storage_key,mime_type,size,original_filename)
            VALUES (?,?,?,?,?,?,?)")
            .bind(&file.uuid).bind(file.business).bind(public).bind(&file.key).bind(&file.mime)
            .bind(file.size).bind(&file.name).execute(&self.0).await.map_err(|e|e.to_string())?;
        Ok(())
    }
    async fn upload_key(&self, hash: &str) -> Option<(i64, i64)> {
        sqlx::query_as("SELECT owner_id,business_id FROM hub_api_keys
            WHERE key_hash=? AND is_active=TRUE AND (expires_at IS NULL OR expires_at>CURRENT_TIMESTAMP)
            AND JSON_CONTAINS(scopes,JSON_QUOTE('upload')) LIMIT 1")
            .bind(hash).fetch_optional(&self.0).await.ok().flatten()
    }
    async fn file(&self, access: Access, id: &str) -> Result<Option<File>, String> {
        let (signed, business) = match access {
            Access::Signed => (true, None),
            Access::PublicOrTenant(id) => (false, id),
        };
        let row = sqlx::query_as(
            "SELECT storage_key,mime_type,file_uuid,original_filename,size,CAST(created_at AS DATETIME) AS created_at,business_id FROM cdn_files
            WHERE file_uuid=? AND (? OR is_public=TRUE OR business_id=?)",
        )
        .bind(id)
        .bind(signed)
        .bind(business)
        .fetch_optional(&self.0)
        .await
        .map_err(|e|e.to_string())?;
        Ok(
            row.map(|(key, mime, uuid, name, size, created, business)| File {
                business,
                key,
                mime,
                uuid,
                name,
                size,
                created,
            }),
        )
    }

    async fn variants(&self, file: &File) -> Result<Vec<String>, String> {
        sqlx::query_scalar(
            "SELECT t.storage_key FROM cdn_transformations t
            JOIN cdn_files f ON f.id=t.file_id WHERE f.file_uuid=? AND f.business_id=?",
        )
        .bind(&file.uuid)
        .bind(file.business)
        .fetch_all(&self.0)
        .await
        .map_err(|e| e.to_string())
    }

    async fn remove_variants(&self, file: &File) -> Result<u64, String> {
        sqlx::query(
            "DELETE t FROM cdn_transformations t
            JOIN cdn_files f ON f.id=t.file_id WHERE f.file_uuid=? AND f.business_id=?",
        )
        .bind(&file.uuid)
        .bind(file.business)
        .execute(&self.0)
        .await
        .map(|r| r.rows_affected())
        .map_err(|e| e.to_string())
    }
}

pub struct Sidecar {
    socket: PathBuf,
    storage: Option<std::sync::Arc<Storage>>,
    slots: Semaphore,
}

impl Sidecar {
    pub fn from_env(storage: Option<std::sync::Arc<Storage>>) -> Self {
        let slots = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        Self {
            socket: env_or_default("MEDIA_ENGINE_PATH", "/run/media-engine/engine.sock").into(),
            storage,
            slots: Semaphore::new(slots),
        }
    }
}

impl Sidecar {
    async fn stage(&self, key: &str) -> io::Result<tempfile::TempPath> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| io::Error::other("storage unavailable"))?;
        let directory = self
            .socket
            .parent()
            .ok_or_else(|| io::Error::other("missing media directory"))?;
        let (file, path) = tempfile::NamedTempFile::new_in(directory)?.into_parts();
        let mut writer = tokio::fs::File::from_std(file);
        storage.download(key, &mut writer).await?;
        Ok(path)
    }

    async fn run(&self, args: &[&str]) -> io::Result<Vec<u8>> {
        #[cfg(unix)]
        {
            onion_platform::media::run(&self.socket, args).await
        }
        #[cfg(not(unix))]
        {
            Err(io::Error::other("media sidecar requires Unix"))
        }
    }
    async fn render(&self, input: &std::path::Path, params: &Transform) -> io::Result<Vec<u8>> {
        let output = tempfile::NamedTempFile::new_in(
            input
                .parent()
                .ok_or_else(|| io::Error::other("missing media directory"))?,
        )?
        .into_temp_path();
        let invalid = || io::Error::other("invalid media path");
        self.run(&[
            "transform",
            "--input",
            input.to_str().ok_or_else(invalid)?,
            "--output",
            output.to_str().ok_or_else(invalid)?,
            "--chain",
            &params.chain,
            "--format",
            &params.format,
            "--quality",
            &params.quality.to_string(),
        ])
        .await?;
        tokio::fs::read(&output).await
    }
}

#[async_trait::async_trait]
impl Analyzer for Sidecar {
    async fn convert(&self, data: &[u8], params: &Transform) -> io::Result<Vec<u8>> {
        let _slot = self.slots.acquire().await.map_err(io::Error::other)?;
        let dir = self
            .socket
            .parent()
            .ok_or_else(|| io::Error::other("missing media directory"))?;
        let input = tempfile::NamedTempFile::new_in(dir)?.into_temp_path();
        tokio::fs::write(&input, data).await?;
        self.render(&input, params).await
    }
    async fn transform(&self, source: &str, target: &str, params: &Transform) -> io::Result<()> {
        let _slot = self.slots.acquire().await.map_err(io::Error::other)?;
        let input = self.stage(source).await?;
        let data = self.render(&input, params).await?;
        self.storage
            .as_ref()
            .ok_or_else(|| io::Error::other("storage unavailable"))?
            .upload(target, &params.mime(), data.into())
            .await
    }
    async fn analyze(&self, key: &str, metric: &str, x: &str, y: &str) -> io::Result<Vec<u8>> {
        let _slot = self.slots.acquire().await.map_err(io::Error::other)?;
        let path = self.stage(key).await?;
        let input = path
            .to_str()
            .ok_or_else(|| io::Error::other("invalid media path"))?;
        let mut args = vec!["analyze", "--input", input, "--metric", metric];
        if metric == "blurhash" {
            for (flag, value) in [("--x", x.trim()), ("--y", y.trim())] {
                if !value.is_empty() {
                    if !value.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(io::Error::other("invalid blurhash dimensions"));
                    }
                    args.extend([flag, value]);
                }
            }
        }
        self.run(&args).await
    }
}

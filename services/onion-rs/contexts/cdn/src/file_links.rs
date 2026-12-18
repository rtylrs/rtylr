use sqlx::MySqlPool;
use url::Url;

pub struct FileLinks {
    pub base: String,
    pub secret: String,
}
impl FileLinks {
    pub fn is_file(&self, raw: &str) -> bool {
        self.id(raw).is_some()
    }
    fn id(&self, raw: &str) -> Option<String> {
        let base = Url::parse(&self.base).ok()?;
        let url = base.join(raw.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str() != base.host_str()
                && !matches!(
                    url.host_str(),
                    Some("api.voxire.com" | "api.voxire.dev" | "cdn.voxire.com" | "cdn.voxire.dev")
                )
        {
            return None;
        }
        let id = url.path().strip_prefix("/files/")?;
        let canonical = uuid::Uuid::parse_str(id).ok()?.to_string();
        (canonical == id).then_some(canonical)
    }
    pub async fn owned(&self, pool: &MySqlPool, b: i64, raw: &str) -> sqlx::Result<Option<String>> {
        let Some(id) = self.id(raw) else {
            return Ok(None);
        };
        Ok(
            sqlx::query("SELECT 1 FROM cdn_files WHERE business_id=? AND file_uuid=?")
                .bind(b)
                .bind(&id)
                .fetch_optional(pool)
                .await?
                .map(|_| format!("{}/files/{id}", self.base)),
        )
    }
    pub async fn delivery(&self, pool: &MySqlPool, b: i64, raw: &str) -> Option<String> {
        let id = self.id(raw)?;
        let public = sqlx::query_scalar::<_, bool>(
            "SELECT is_public FROM cdn_files WHERE business_id=? AND file_uuid=?",
        )
        .bind(b)
        .bind(&id)
        .fetch_optional(pool)
        .await
        .ok()??;
        let path = format!("/files/{id}");
        if public {
            return Some(format!("{}{path}", self.base));
        }
        if self.secret.is_empty() {
            return None;
        }
        let expires = ((chrono::Utc::now().timestamp() / 3600 + 2) * 3600).to_string();
        let sig = crate::domain::signature(
            &self.secret,
            &path,
            vec![("expires".into(), expires.as_str().into())],
        );
        Some(format!("{}{path}?expires={expires}&sig={sig}", self.base))
    }
}

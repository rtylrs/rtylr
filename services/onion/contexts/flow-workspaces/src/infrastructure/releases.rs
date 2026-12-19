use super::{Page, Store};
use crate::domain::{releases::version_name, Caller};
use sqlx::{types::Json, Row};
use voxie_contracts::contracts::flow::project::v2::types::{
    GetReleaseChangelogResponse, ProjectRelease, ReleasePullRequest, ReleaseTask,
};
impl Store {
    pub async fn releases_enabled(&self, c: Caller, changelog: bool) -> sqlx::Result<bool> {
        use onion_platform::feature_flags::enabled;
        let mut db = self.0.acquire().await?;
        Ok(
            enabled(&mut db, "app.flow.releases", c.business, c.user).await?
                && (!changelog
                    || enabled(&mut db, "app.flow.changelog", c.business, c.user).await?),
        )
    }
    pub async fn releases(
        &self,
        b: i64,
        p: i64,
        page: &Page,
    ) -> sqlx::Result<(Vec<ProjectRelease>, i64)> {
        let total = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flow_releases WHERE business_id=? AND project_id=?",
        )
        .bind(b)
        .bind(p)
        .fetch_one(&self.0)
        .await?;
        let mut releases=sqlx::query("SELECT id,version,source,environment,url,DATE_FORMAT(released_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(changelog_updated_at,'%Y-%m-%dT%H:%i:%sZ') FROM flow_releases WHERE business_id=? AND project_id=? ORDER BY released_at DESC,id DESC LIMIT ? OFFSET ?")
            .bind(b).bind(p).bind(page.limit).bind(page.offset().min(i32::MAX.into())).try_map(|r:sqlx::mysql::MySqlRow|{
                let version:String=r.try_get(1)?;
                Ok(ProjectRelease{id:r.try_get(0)?,named_after_version:version_name(&version),version,source:r.try_get(2)?,environment:r.try_get(3)?,url:r.try_get(4)?,released_at:r.try_get(5)?,changelog_updated_at:r.try_get(6)?,tasks:vec![]})
            }).fetch_all(&self.0).await?;
        if releases.is_empty() {
            return Ok((releases, total));
        }
        let ids = releases.iter().map(|r| r.id).collect::<Vec<_>>();
        let rows=sqlx::query("SELECT CAST(j.pos AS SIGNED), t.id,t.title,t.task_type,rt.internal_only,l.url,COALESCE(l.ref,'') FROM JSON_TABLE(?,'$[*]' COLUMNS(pos FOR ORDINALITY,rid BIGINT PATH '$')) j
            JOIN flow_release_tasks rt ON rt.release_id=j.rid AND rt.business_id=? JOIN flow_tasks t ON t.id=rt.task_id AND t.business_id=rt.business_id
            LEFT JOIN flow_task_links l ON l.task_id=t.id AND l.business_id=t.business_id AND l.kind='github_pr' ORDER BY t.id,l.id")
            .bind(Json(ids)).bind(b).fetch_all(&self.0).await?;
        for row in rows {
            let pos = row.try_get::<i64, _>(0)? as usize;
            let tasks = &mut releases[pos - 1].tasks;
            let id = row.try_get(1)?;
            if tasks.last().is_none_or(|t| t.id != id) {
                tasks.push(ReleaseTask {
                    id,
                    identifier: format!("T-{id}"),
                    title: row.try_get(2)?,
                    task_type: row.try_get(3)?,
                    internal_only: row.try_get(4)?,
                    pull_requests: vec![],
                });
            }
            if let Some(url) = row.try_get::<Option<String>, _>(5)? {
                tasks
                    .last_mut()
                    .unwrap()
                    .pull_requests
                    .push(ReleasePullRequest {
                        url,
                        r#ref: row.try_get(6)?,
                    })
            }
        }
        Ok((releases, total))
    }
    pub async fn manual_release(
        &self,
        c: Caller,
        p: i64,
        version: &str,
        ids: &[i64],
    ) -> sqlx::Result<Option<ProjectRelease>> {
        let mut tx = self.0.begin().await?;
        let ids=sqlx::query_scalar::<_,i64>("SELECT t.id FROM flow_tasks t LEFT JOIN flow_release_tasks rt ON rt.business_id=t.business_id AND rt.task_id=t.id
            WHERE t.business_id=? AND t.project_id=? AND t.id IN (SELECT tid FROM JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j) AND rt.task_id IS NULL ORDER BY t.id FOR UPDATE")
            .bind(c.business).bind(p).bind(Json(ids)).fetch_all(&mut *tx).await?;
        if ids.is_empty() {
            return Ok(None);
        }
        let now = chrono::Utc::now();
        let id=sqlx::query("INSERT INTO flow_releases(business_id,project_id,version,source,released_at,created_by) VALUES(?,?,?,'manual',?,?)")
            .bind(c.business).bind(p).bind(version).bind(now.format("%Y-%m-%d %H:%M:%S").to_string()).bind(c.user);
        let id = id.execute(&mut *tx).await?.last_insert_id() as i64;
        sqlx::query("INSERT INTO flow_release_tasks(release_id,business_id,task_id) SELECT ?,?,tid FROM JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j")
            .bind(id).bind(c.business).bind(Json(&ids)).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(Some(ProjectRelease {
            id,
            version: version.into(),
            source: "manual".into(),
            released_at: now.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            named_after_version: version_name(version),
            tasks: ids
                .into_iter()
                .map(|id| ReleaseTask {
                    id,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))
    }
    pub async fn release_project(&self, b: i64, id: i64) -> sqlx::Result<i64> {
        sqlx::query_scalar("SELECT project_id FROM flow_releases WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .fetch_one(&self.0)
            .await
    }
    pub async fn undo_release(&self, b: i64, id: i64) -> sqlx::Result<Vec<i64>> {
        let mut tx = self.0.begin().await?;
        let tasks=sqlx::query_scalar("SELECT t.id FROM flow_release_tasks rt JOIN flow_tasks t ON t.id=rt.task_id AND t.business_id=rt.business_id WHERE rt.business_id=? AND rt.release_id=? ORDER BY t.id FOR UPDATE").bind(b).bind(id).fetch_all(&mut *tx).await?;
        sqlx::query("DELETE FROM flow_release_tasks WHERE business_id=? AND release_id=?")
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if sqlx::query("DELETE FROM flow_releases WHERE business_id=? AND id=?")
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 0
        {
            return Err(sqlx::Error::RowNotFound);
        }
        tx.commit().await?;
        Ok(tasks)
    }
    pub async fn changelog(
        &self,
        b: i64,
        id: i64,
        internal: bool,
    ) -> sqlx::Result<GetReleaseChangelogResponse> {
        sqlx::query("SELECT IF(?,COALESCE(changelog_internal,''),''),COALESCE(changelog_client,''),changelog_language,DATE_FORMAT(changelog_updated_at,'%Y-%m-%dT%H:%i:%sZ') FROM flow_releases WHERE business_id=? AND id=?")
            .bind(internal).bind(b).bind(id).try_map(|r:sqlx::mysql::MySqlRow|Ok(GetReleaseChangelogResponse{changelog_internal:r.try_get(0)?,changelog_client:r.try_get(1)?,language:r.try_get(2)?,internal_visible:internal,updated_at:r.try_get(3)?})).fetch_one(&self.0).await
    }
    pub async fn save_changelog(
        &self,
        b: i64,
        id: i64,
        internal: &str,
        client: &str,
        language: &str,
    ) -> sqlx::Result<()> {
        sqlx::query("UPDATE flow_releases SET changelog_internal=?,changelog_client=?,changelog_language=?,changelog_updated_at=NOW() WHERE business_id=? AND id=?").bind(internal).bind(client).bind(language).bind(b).bind(id).execute(&self.0).await?;
        Ok(())
    }
    pub async fn release_internal(
        &self,
        b: i64,
        id: i64,
        task: i64,
        internal: bool,
    ) -> sqlx::Result<()> {
        if sqlx::query("UPDATE flow_release_tasks SET internal_only=? WHERE business_id=? AND release_id=? AND task_id=?").bind(internal).bind(b).bind(id).bind(task).execute(&self.0).await?.rows_affected()==0{return Err(sqlx::Error::RowNotFound)}
        Ok(())
    }
}

use super::Store;
use crate::domain::github_webhook::{
    ChangedTask, MergedPullRequest, WebhookEffect, WebhookInstallation, DEPLOYMENT_BUILDING,
};
use chrono::{Duration, NaiveDateTime};
use sqlx::{MySqlConnection, QueryBuilder, Row};
use std::collections::HashSet;

const GITHUB_DEPLOYMENT_RETENTION_DAYS: i64 = 30;
const GITHUB_DELIVERY_RETENTION_DAYS: i64 = 7;

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(",")
}

fn pull_request_ref(full_name: &str, number: i64) -> String {
    format!("{full_name}#{number}")
}

impl Store {
    pub async fn github_installation_by_installation_id(
        &self,
        installation_id: i64,
    ) -> sqlx::Result<Option<WebhookInstallation>> {
        let row = sqlx::query(
            "SELECT business_id, installation_id FROM flow_github_installations WHERE installation_id = ?",
        )
        .bind(installation_id)
        .fetch_optional(&self.0)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(WebhookInstallation {
            business_id: row.try_get(0)?,
            installation_id: row.try_get(1)?,
        }))
    }

    pub async fn list_installation_project_repository_ids(
        &self,
        business: i64,
        installation: i64,
    ) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar(
            "SELECT DISTINCT repository_id FROM flow_project_repositories WHERE business_id = ? AND installation_id = ?",
        )
        .bind(business)
        .bind(installation)
        .fetch_all(&self.0)
        .await
    }

    pub async fn feature_flag_enabled(&self, key: &str, business: i64) -> bool {
        let mut db = match self.0.acquire().await {
            Ok(db) => db,
            Err(error) => {
                eprintln!("Flow feature flag connection failed: {error}");
                return false;
            }
        };
        match onion_platform::feature_flags::enabled(&mut db, key, business, 0).await {
            Ok(enabled) => enabled,
            Err(error) => {
                eprintln!("Flow feature flag lookup failed: {error}");
                false
            }
        }
    }

    pub async fn apply_github_webhook(&self, effect: &WebhookEffect) -> sqlx::Result<bool> {
        let mut tx = self.0.begin().await?;
        let recorded = sqlx::query(
            "INSERT IGNORE INTO flow_github_webhook_deliveries (delivery_id, business_id, event) VALUES (?, ?, ?)",
        )
        .bind(&effect.delivery_id)
        .bind(effect.business_id)
        .bind(&effect.event)
        .execute(&mut *tx)
        .await?;
        if recorded.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Ok(true);
        }
        apply_webhook_effect(&mut tx, effect).await?;
        apply_code_effect(&mut tx, effect).await?;
        sqlx::query("DELETE FROM flow_github_webhook_deliveries WHERE received_at < ? LIMIT 500")
            .bind(effect.received_at - Duration::days(GITHUB_DELIVERY_RETENTION_DAYS))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(false)
    }

    pub async fn unreleased_merged_pull_requests(
        &self,
        business: i64,
        repository: i64,
        merged_before: NaiveDateTime,
        limit: i64,
    ) -> sqlx::Result<Vec<MergedPullRequest>> {
        let rows = sqlx::query(
            "SELECT DISTINCT gpr.number, gpr.merge_commit_sha, CAST(gpr.merged_at AS DATETIME) AS merged_at
  FROM flow_github_pull_requests gpr
  JOIN flow_task_links l
    ON l.business_id = gpr.business_id AND l.kind = ? AND l.ref = CONCAT(gpr.repo_full_name, '#', gpr.number)
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
  JOIN flow_project_repositories pr
    ON pr.business_id = t.business_id AND pr.project_id = t.project_id AND pr.repository_id = gpr.repository_id
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE gpr.business_id = ? AND gpr.repository_id = ? AND gpr.state = 'merged'
   AND gpr.merged_at IS NOT NULL AND gpr.merged_at <= ? AND rt.task_id IS NULL
 ORDER BY merged_at DESC
 LIMIT ?",
        )
        .bind("github_pr")
        .bind(business)
        .bind(repository)
        .bind(merged_before)
        .bind(limit)
        .fetch_all(&self.0)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(MergedPullRequest {
                number: row.try_get(0)?,
                merge_commit_sha: row.try_get(1)?,
            });
        }
        Ok(out)
    }

    pub async fn tasks_linked_to_github_change(
        &self,
        effect: &WebhookEffect,
    ) -> sqlx::Result<Vec<ChangedTask>> {
        let mut refs = HashSet::new();
        for pr in &effect.pull_requests {
            refs.insert(pull_request_ref(&pr.repo_full_name, pr.number));
        }
        for check in &effect.checks {
            let rows = sqlx::query(
                "SELECT repo_full_name, number FROM flow_github_pull_requests WHERE business_id = ? AND repository_id = ? AND head_sha = ?",
            )
            .bind(effect.business_id)
            .bind(check.repository_id)
            .bind(&check.head_sha)
            .fetch_all(&self.0)
            .await?;
            for row in rows {
                let name: String = row.try_get(0)?;
                refs.insert(pull_request_ref(&name, row.try_get(1)?));
            }
        }
        for deployment in &effect.deployments {
            for reference in self
                .pull_requests_of_deployment(
                    effect.business_id,
                    deployment.repository_id,
                    deployment.pr_number,
                    &deployment.sha,
                )
                .await?
            {
                refs.insert(reference);
            }
        }
        for deletion in &effect.deleted_comments {
            for reference in self
                .pull_requests_of_deployment(
                    effect.business_id,
                    deletion.repository_id,
                    deletion.pr_number,
                    "",
                )
                .await?
            {
                refs.insert(reference);
            }
        }
        let mut out = Vec::new();
        if !refs.is_empty() {
            let mut refs = refs.into_iter().collect::<Vec<_>>();
            refs.sort();
            let sql = format!(
                "SELECT DISTINCT t.id, t.project_id FROM flow_task_links l
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
 WHERE l.business_id = ? AND l.kind = ? AND l.ref IN ({})",
                placeholders(refs.len())
            );
            let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(effect.business_id)
                .bind("github_pr");
            for reference in &refs {
                query = query.bind(reference);
            }
            for row in query.fetch_all(&self.0).await? {
                out.push(ChangedTask {
                    id: row.try_get(0)?,
                    project_id: row.try_get(1)?,
                });
            }
        }
        out.extend(self.tasks_released_by(effect).await?);
        Ok(out)
    }

    async fn pull_requests_of_deployment(
        &self,
        business: i64,
        repository: i64,
        pr_number: i64,
        sha: &str,
    ) -> sqlx::Result<Vec<String>> {
        let rows = sqlx::query(
            "SELECT repo_full_name, number FROM flow_github_pull_requests
 WHERE business_id = ? AND repository_id = ? AND ((? > 0 AND number = ?) OR (? <> '' AND head_sha = ?))",
        )
        .bind(business)
        .bind(repository)
        .bind(pr_number)
        .bind(pr_number)
        .bind(sha)
        .bind(sha)
        .fetch_all(&self.0)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let name: String = row.try_get(0)?;
            out.push(pull_request_ref(&name, row.try_get(1)?));
        }
        Ok(out)
    }

    async fn tasks_released_by(&self, effect: &WebhookEffect) -> sqlx::Result<Vec<ChangedTask>> {
        if effect.releases.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT DISTINCT t.id, t.project_id FROM flow_releases rel
  JOIN flow_release_tasks rt ON rt.release_id = rel.id
  JOIN flow_tasks t ON t.id = rt.task_id AND t.business_id = rel.business_id
 WHERE rel.business_id = ? AND rel.external_id IN ({})",
            placeholders(effect.releases.len())
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(effect.business_id);
        for release in &effect.releases {
            query = query.bind(&release.external_id);
        }
        let rows = query.fetch_all(&self.0).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(ChangedTask {
                id: row.try_get(0)?,
                project_id: row.try_get(1)?,
            });
        }
        Ok(out)
    }
}

async fn apply_webhook_effect(
    tx: &mut MySqlConnection,
    effect: &WebhookEffect,
) -> sqlx::Result<()> {
    if effect.revoke_github_user_id != 0 {
        sqlx::query("DELETE FROM flow_github_user_links WHERE github_user_id = ?")
            .bind(effect.revoke_github_user_id)
            .execute(&mut *tx)
            .await?;
    }
    if effect.installation_id == 0 {
        return Ok(());
    }
    if effect.delete_installation {
        sqlx::query(
            "DELETE FROM flow_project_repositories WHERE business_id = ? AND installation_id = ?",
        )
        .bind(effect.business_id)
        .bind(effect.installation_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM flow_github_installations WHERE business_id = ? AND installation_id = ?",
        )
        .bind(effect.business_id)
        .bind(effect.installation_id)
        .execute(&mut *tx)
        .await?;
        return Ok(());
    }
    if effect.set_suspended {
        sqlx::query(
            "UPDATE flow_github_installations SET suspended_at = ? WHERE business_id = ? AND installation_id = ?",
        )
        .bind(effect.suspended_at)
        .bind(effect.business_id)
        .bind(effect.installation_id)
        .execute(&mut *tx)
        .await?;
    }
    for repository_id in &effect.remove_repository_ids {
        sqlx::query(
            "DELETE FROM flow_project_repositories WHERE business_id = ? AND installation_id = ? AND repository_id = ?",
        )
        .bind(effect.business_id)
        .bind(effect.installation_id)
        .bind(*repository_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE flow_github_installations SET last_webhook_at = ?, last_webhook_event = ? WHERE business_id = ? AND installation_id = ?",
    )
    .bind(effect.received_at)
    .bind(&effect.event)
    .bind(effect.business_id)
    .bind(effect.installation_id)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn apply_code_effect(tx: &mut MySqlConnection, effect: &WebhookEffect) -> sqlx::Result<()> {
    for pr in &effect.pull_requests {
        sqlx::query(
            "INSERT INTO flow_github_pull_requests
  (business_id, repository_id, repo_full_name, number, title, state, head_sha, head_ref, html_url, merged_at, merge_commit_sha)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE repo_full_name = VALUES(repo_full_name), title = VALUES(title), state = VALUES(state),
  head_sha = IF(VALUES(head_sha) = '', head_sha, VALUES(head_sha)), head_ref = VALUES(head_ref),
  html_url = VALUES(html_url), merged_at = COALESCE(VALUES(merged_at), merged_at),
  merge_commit_sha = IF(VALUES(merge_commit_sha) = '', merge_commit_sha, VALUES(merge_commit_sha))",
        )
        .bind(effect.business_id)
        .bind(pr.repository_id)
        .bind(&pr.repo_full_name)
        .bind(pr.number)
        .bind(&pr.title)
        .bind(&pr.state)
        .bind(&pr.head_sha)
        .bind(&pr.head_ref)
        .bind(&pr.html_url)
        .bind(pr.merged_at)
        .bind(&pr.merge_commit_sha)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE flow_task_links SET state = ? WHERE business_id = ? AND kind = ? AND ref = ?",
        )
        .bind(&pr.state)
        .bind(effect.business_id)
        .bind("github_pr")
        .bind(pull_request_ref(&pr.repo_full_name, pr.number))
        .execute(&mut *tx)
        .await?;
    }
    for check in &effect.checks {
        sqlx::query(
            "INSERT INTO flow_github_checks
  (business_id, repository_id, head_sha, external_id, name, status, conclusion, details_url)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE name = VALUES(name),
  conclusion = IF(status = 'completed' AND VALUES(status) <> 'completed', conclusion, VALUES(conclusion)),
  status = IF(status = 'completed' AND VALUES(status) <> 'completed', status, VALUES(status)),
  details_url = IF(VALUES(details_url) = '', details_url, VALUES(details_url))",
        )
        .bind(effect.business_id)
        .bind(check.repository_id)
        .bind(&check.head_sha)
        .bind(&check.external_id)
        .bind(&check.name)
        .bind(&check.status)
        .bind(&check.conclusion)
        .bind(&check.details_url)
        .execute(&mut *tx)
        .await?;
    }
    apply_deployments(&mut *tx, effect).await?;
    apply_releases(&mut *tx, effect).await?;
    Ok(())
}

async fn apply_deployments(tx: &mut MySqlConnection, effect: &WebhookEffect) -> sqlx::Result<()> {
    let mut repositories = HashSet::new();
    for deployment in &effect.deployments {
        repositories.insert(deployment.repository_id);
        let state = if deployment.state.is_empty() {
            DEPLOYMENT_BUILDING
        } else {
            deployment.state.as_str()
        };
        sqlx::query(
            "INSERT INTO flow_github_deployments
  (business_id, repository_id, external_id, source, sha, ref, pr_number, environment, production, state, url, log_url, source_updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE
  sha = IF(VALUES(sha) = '', sha, VALUES(sha)),
  ref = IF(VALUES(ref) = '', ref, VALUES(ref)),
  pr_number = IF(VALUES(pr_number) = 0, pr_number, VALUES(pr_number)),
  environment = IF(VALUES(environment) = '', environment, VALUES(environment)),
  production = VALUES(production),
  url = IF(VALUES(url) = '' OR (source = 'comment' AND source_updated_at > VALUES(source_updated_at)), url, VALUES(url)),
  log_url = IF(VALUES(log_url) = '', log_url, VALUES(log_url)),
  state = IF(? = ''
    OR (source = 'comment' AND source_updated_at > VALUES(source_updated_at))
    OR (source <> 'comment' AND state IN ('ready', 'failed', 'inactive') AND VALUES(state) = 'building'),
    state, VALUES(state)),
  source_updated_at = IF(source_updated_at IS NULL OR source_updated_at < VALUES(source_updated_at),
    VALUES(source_updated_at), source_updated_at)",
        )
        .bind(effect.business_id)
        .bind(deployment.repository_id)
        .bind(&deployment.external_id)
        .bind(&deployment.source)
        .bind(&deployment.sha)
        .bind(&deployment.reference)
        .bind(deployment.pr_number)
        .bind(&deployment.environment)
        .bind(deployment.production)
        .bind(state)
        .bind(&deployment.url)
        .bind(&deployment.log_url)
        .bind(deployment.source_updated_at)
        .bind(&deployment.state)
        .execute(&mut *tx)
        .await?;
    }
    for deletion in &effect.deleted_comments {
        repositories.insert(deletion.repository_id);
        sqlx::query(
            "DELETE FROM flow_github_deployments WHERE business_id = ? AND repository_id = ? AND source = 'comment' AND external_id LIKE ?",
        )
        .bind(effect.business_id)
        .bind(deletion.repository_id)
        .bind(format!("comment:{}:%", deletion.comment_id))
        .execute(&mut *tx)
        .await?;
    }
    for repository in repositories {
        sqlx::query(
            "DELETE FROM flow_github_deployments WHERE business_id = ? AND repository_id = ? AND updated_at < ?",
        )
        .bind(effect.business_id)
        .bind(repository)
        .bind(effect.received_at - Duration::days(GITHUB_DEPLOYMENT_RETENTION_DAYS))
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

async fn apply_releases(tx: &mut MySqlConnection, effect: &WebhookEffect) -> sqlx::Result<()> {
    for release in &effect.releases {
        if release.pr_numbers.is_empty() {
            continue;
        }
        let project_ids = sqlx::query_scalar::<_, i64>(
            "SELECT project_id FROM flow_project_repositories WHERE business_id = ? AND repository_id = ? ORDER BY project_id FOR UPDATE",
        )
        .bind(effect.business_id)
        .bind(release.repository_id)
        .fetch_all(&mut *tx)
        .await?;
        let in_placeholders = placeholders(release.pr_numbers.len());
        for project_id in project_ids {
            let existing = sqlx::query_scalar::<_, i64>(
                "SELECT id FROM flow_releases WHERE business_id = ? AND project_id = ? AND external_id = ?",
            )
            .bind(effect.business_id)
            .bind(project_id)
            .bind(&release.external_id)
            .fetch_all(&mut *tx)
            .await?;
            if !existing.is_empty() {
                continue;
            }
            let sql = format!(
                "SELECT DISTINCT t.id FROM flow_task_links l
  JOIN flow_tasks t ON t.id = l.task_id AND t.business_id = l.business_id
  JOIN flow_github_pull_requests gpr
    ON gpr.business_id = l.business_id AND CONCAT(gpr.repo_full_name, '#', gpr.number) = l.ref
  LEFT JOIN flow_release_tasks rt ON rt.business_id = t.business_id AND rt.task_id = t.id
 WHERE l.business_id = ? AND l.kind = ? AND t.project_id = ? AND gpr.repository_id = ?
   AND gpr.state = 'merged' AND gpr.merged_at IS NOT NULL AND gpr.merged_at <= ?
   AND gpr.number IN ({in_placeholders}) AND rt.task_id IS NULL
 ORDER BY t.id"
            );
            let mut query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql.as_str()))
                .bind(effect.business_id)
                .bind("github_pr")
                .bind(project_id)
                .bind(release.repository_id)
                .bind(release.released_at);
            for number in &release.pr_numbers {
                query = query.bind(*number);
            }
            let task_ids = query.fetch_all(&mut *tx).await?;
            if task_ids.is_empty() {
                continue;
            }
            let inserted = sqlx::query(
                "INSERT INTO flow_releases
  (business_id, project_id, version, source, external_id, environment, url, released_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(effect.business_id)
            .bind(project_id)
            .bind(&release.version)
            .bind(&release.source)
            .bind(&release.external_id)
            .bind(&release.environment)
            .bind(&release.url)
            .bind(release.released_at)
            .execute(&mut *tx)
            .await?;
            let release_id = inserted.last_insert_id() as i64;
            insert_release_tasks(&mut *tx, effect.business_id, release_id, &task_ids).await?;
        }
    }
    Ok(())
}

async fn insert_release_tasks(
    tx: &mut MySqlConnection,
    business: i64,
    release_id: i64,
    task_ids: &[i64],
) -> sqlx::Result<()> {
    let mut ids = task_ids.to_vec();
    ids.sort_unstable();
    let mut builder = QueryBuilder::<sqlx::MySql>::new(
        "INSERT IGNORE INTO flow_release_tasks (release_id, business_id, task_id) ",
    );
    builder.push_values(ids.iter(), |mut row, task_id| {
        row.push_bind(release_id)
            .push_bind(business)
            .push_bind(*task_id);
    });
    let added = builder.build().execute(&mut *tx).await?.rows_affected();
    if added == 0 {
        sqlx::query("DELETE FROM flow_releases WHERE id = ? AND business_id = ?")
            .bind(release_id)
            .bind(business)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

use super::Store;
use crate::domain::{
    github::{
        checks_state, Check, Error, Installation, Preview, ProjectRepository, TaskPullRequest,
        UserLink, PREVIEWS_FLAG,
    },
    Caller,
};
use sqlx::Row;
use std::collections::HashSet;

struct LinkedPullRequest {
    url: String,
    reference: String,
    known: bool,
    repository_id: i64,
    number: i64,
    title: String,
    state: String,
    head_sha: String,
}

fn duplicate(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|e| e.is_unique_violation())
}

impl Store {
    pub async fn github_installation(&self, business: i64) -> Result<Option<Installation>, Error> {
        let row = sqlx::query(
            "SELECT business_id, installation_id, account_login, account_type, installed_by,
       suspended_at IS NOT NULL,
       COALESCE(DATE_FORMAT(last_webhook_at,'%Y-%m-%dT%H:%i:%sZ'), ''),
       last_webhook_event,
       COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'), '0001-01-01T00:00:00Z')
FROM flow_github_installations WHERE business_id = ?",
        )
        .bind(business)
        .fetch_optional(&self.0)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let last_webhook_at: String = row.try_get(6)?;
        Ok(Some(Installation {
            business_id: row.try_get(0)?,
            installation_id: row.try_get(1)?,
            account_login: row.try_get(2)?,
            account_type: row.try_get(3)?,
            installed_by: row.try_get(4)?,
            suspended: row.try_get(5)?,
            last_webhook_at: (!last_webhook_at.is_empty()).then_some(last_webhook_at),
            last_webhook_event: row.try_get(7)?,
            created_at: row.try_get(8)?,
        }))
    }
    pub async fn create_github_installation(
        &self,
        business: i64,
        installation_id: i64,
        login: &str,
        account_type: &str,
        installed_by: i64,
    ) -> Result<(), Error> {
        let result = sqlx::query(
            "INSERT INTO flow_github_installations (business_id, installation_id, account_login, account_type, installed_by) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business)
        .bind(installation_id)
        .bind(login)
        .bind(account_type)
        .bind(installed_by)
        .execute(&self.0)
        .await;
        if let Err(e) = result {
            if duplicate(&e) {
                return Err(Error::InstallationClaimed);
            }
            return Err(e.into());
        }
        Ok(())
    }
    pub async fn update_github_installation_account(
        &self,
        business: i64,
        installation_id: i64,
        login: &str,
        account_type: &str,
    ) -> Result<(), Error> {
        sqlx::query(
            "UPDATE flow_github_installations SET account_login = ?, account_type = ? WHERE business_id = ? AND installation_id = ?",
        )
        .bind(login)
        .bind(account_type)
        .bind(business)
        .bind(installation_id)
        .execute(&self.0)
        .await?;
        Ok(())
    }
    pub async fn delete_github_installation(&self, business: i64) -> Result<(), Error> {
        let mut tx = self.0.begin().await?;
        sqlx::query("DELETE FROM flow_project_repositories WHERE business_id = ?")
            .bind(business)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM flow_github_installations WHERE business_id = ?")
            .bind(business)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn list_project_repositories(
        &self,
        business: i64,
        project: i64,
    ) -> Result<Vec<ProjectRepository>, Error> {
        let rows = sqlx::query(
            "SELECT repository_id, full_name, is_private, COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'), '0001-01-01T00:00:00Z')
FROM flow_project_repositories
WHERE business_id = ? AND project_id = ?
ORDER BY full_name ASC, repository_id ASC",
        )
        .bind(business)
        .bind(project)
        .fetch_all(&self.0)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(ProjectRepository {
                repository_id: row.try_get(0)?,
                full_name: row.try_get(1)?,
                private: row.try_get(2)?,
                created_at: row.try_get(3)?,
            });
        }
        Ok(out)
    }
    pub async fn replace_project_repositories(
        &self,
        business: i64,
        project: i64,
        installation: i64,
        caller: i64,
        repos: &[(i64, String, bool)],
    ) -> Result<(), Error> {
        let mut tx = self.0.begin().await?;
        sqlx::query(
            "DELETE FROM flow_project_repositories WHERE business_id = ? AND project_id = ?",
        )
        .bind(business)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        if !repos.is_empty() {
            sqlx::QueryBuilder::new("INSERT INTO flow_project_repositories (business_id, project_id, installation_id, repository_id, full_name, is_private, added_by) ")
                .push_values(repos, |mut row, (id, full_name, private)| {
                    row.push_bind(business)
                        .push_bind(project)
                        .push_bind(installation)
                        .push_bind(id)
                        .push_bind(full_name)
                        .push_bind(private)
                        .push_bind(caller);
                })
                .build()
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
    pub async fn github_user_link(
        &self,
        business: i64,
        user: i64,
    ) -> Result<Option<UserLink>, Error> {
        let row = sqlx::query(
            "SELECT business_id, user_id, github_user_id, github_login, github_avatar_url, COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'), '0001-01-01T00:00:00Z')
FROM flow_github_user_links
WHERE business_id = ? AND user_id = ?",
        )
        .bind(business)
        .bind(user)
        .fetch_optional(&self.0)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(UserLink {
            business_id: row.try_get(0)?,
            user_id: row.try_get(1)?,
            github_user_id: row.try_get(2)?,
            login: row.try_get(3)?,
            avatar_url: row.try_get(4)?,
            created_at: row.try_get(5)?,
        }))
    }
    pub async fn replace_github_user_link(
        &self,
        business: i64,
        user: i64,
        github_user_id: i64,
        login: &str,
        avatar_url: &str,
    ) -> Result<(), Error> {
        let mut tx = self.0.begin().await?;
        sqlx::query("DELETE FROM flow_github_user_links WHERE business_id = ? AND user_id = ?")
            .bind(business)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        let result = sqlx::query(
            "INSERT INTO flow_github_user_links (business_id, user_id, github_user_id, github_login, github_avatar_url) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business)
        .bind(user)
        .bind(github_user_id)
        .bind(login)
        .bind(avatar_url)
        .execute(&mut *tx)
        .await;
        if let Err(e) = result {
            if duplicate(&e) {
                return Err(Error::AccountLinkedElsewhere);
            }
            return Err(e.into());
        }
        tx.commit().await?;
        Ok(())
    }
    pub async fn delete_github_user_link(&self, business: i64, user: i64) -> Result<(), Error> {
        sqlx::query("DELETE FROM flow_github_user_links WHERE business_id = ? AND user_id = ?")
            .bind(business)
            .bind(user)
            .execute(&self.0)
            .await?;
        Ok(())
    }
    pub async fn previews_enabled(&self, c: Caller) -> sqlx::Result<bool> {
        let mut db = self.0.acquire().await?;
        onion_platform::feature_flags::enabled(&mut db, PREVIEWS_FLAG, c.business, c.user).await
    }
    async fn github_linked_prs(
        &self,
        business: i64,
        task: i64,
    ) -> Result<Vec<LinkedPullRequest>, Error> {
        let rows = sqlx::query(
            "SELECT l.url, COALESCE(l.ref, ''), pr.id IS NOT NULL,
       COALESCE(pr.repository_id, 0), COALESCE(pr.number, 0),
       COALESCE(pr.title, l.title, ''), COALESCE(pr.state, l.state, ''), COALESCE(pr.head_sha, '')
FROM flow_task_links l
LEFT JOIN flow_github_pull_requests pr
  ON pr.business_id = l.business_id AND CONCAT(pr.repo_full_name, '#', pr.number) = l.ref
  AND pr.repo_full_name = LEFT(l.ref, GREATEST(CHAR_LENGTH(l.ref) - CHAR_LENGTH(SUBSTRING_INDEX(l.ref, '#', -1)) - 1, 0))
WHERE l.business_id = ? AND l.kind = 'github_pr' AND l.task_id = ?
ORDER BY l.task_id, l.id",
        )
        .bind(business)
        .bind(task)
        .fetch_all(&self.0)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(LinkedPullRequest {
                url: row.try_get(0)?,
                reference: row.try_get(1)?,
                known: row.try_get(2)?,
                repository_id: row.try_get(3)?,
                number: row.try_get(4)?,
                title: row.try_get(5)?,
                state: row.try_get(6)?,
                head_sha: row.try_get(7)?,
            });
        }
        Ok(out)
    }
    async fn github_checks(
        &self,
        business: i64,
        repository: i64,
        head_sha: &str,
    ) -> Result<Vec<Check>, Error> {
        let rows = sqlx::query(
            "SELECT name, status, conclusion, details_url, COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'), '0001-01-01T00:00:00Z')
FROM flow_github_checks
WHERE business_id = ? AND repository_id = ? AND head_sha = ?
ORDER BY updated_at DESC, id DESC",
        )
        .bind(business)
        .bind(repository)
        .bind(head_sha)
        .fetch_all(&self.0)
        .await?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for row in rows {
            let name: String = row.try_get(0)?;
            if !seen.insert(name.clone()) {
                continue;
            }
            out.push(Check {
                name,
                status: row.try_get(1)?,
                conclusion: row.try_get(2)?,
                details_url: row.try_get(3)?,
                updated_at: row.try_get(4)?,
            });
        }
        Ok(out)
    }
    async fn github_previews(
        &self,
        business: i64,
        pr: &LinkedPullRequest,
    ) -> Result<Vec<Preview>, Error> {
        let rows = sqlx::query(
            "SELECT environment, url, log_url, state, source, external_id,
       COALESCE(DATE_FORMAT(updated_at,'%Y-%m-%dT%H:%i:%sZ'), '0001-01-01T00:00:00Z')
FROM flow_github_deployments
WHERE business_id = ? AND production = 0 AND repository_id = ?
  AND (pr_number = ? OR (sha <> '' AND sha = ?))
ORDER BY updated_at DESC, id DESC",
        )
        .bind(business)
        .bind(pr.repository_id)
        .bind(pr.number)
        .bind(&pr.head_sha)
        .fetch_all(&self.0)
        .await?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for row in rows {
            let environment: String = row.try_get(0)?;
            let url: String = row.try_get(1)?;
            let log_url: String = row.try_get(2)?;
            let state: String = row.try_get(3)?;
            let source: String = row.try_get(4)?;
            let external_id: String = row.try_get(5)?;
            let updated_at: String = row.try_get(6)?;
            let key = if source == "comment" {
                external_id
            } else {
                environment.clone()
            };
            if !seen.insert(key) {
                continue;
            }
            out.push(Preview {
                environment,
                url,
                log_url,
                state,
                source,
                updated_at,
            });
        }
        Ok(out)
    }
    pub async fn github_task_pull_requests(
        &self,
        business: i64,
        task: i64,
        with_previews: bool,
    ) -> Result<Vec<TaskPullRequest>, Error> {
        let linked = self.github_linked_prs(business, task).await?;
        let mut out = Vec::with_capacity(linked.len());
        for pr in linked {
            let (checks, checks_state, previews) = if pr.known {
                let checks = if pr.head_sha.is_empty() {
                    vec![]
                } else {
                    self.github_checks(business, pr.repository_id, &pr.head_sha)
                        .await?
                };
                let state = checks_state(&checks).to_owned();
                let previews = if with_previews {
                    self.github_previews(business, &pr).await?
                } else {
                    vec![]
                };
                (checks, state, previews)
            } else {
                (vec![], "none".into(), vec![])
            };
            out.push(TaskPullRequest {
                url: pr.url,
                reference: pr.reference,
                title: pr.title,
                state: pr.state,
                known: pr.known,
                checks_state,
                checks,
                previews,
            });
        }
        Ok(out)
    }
}

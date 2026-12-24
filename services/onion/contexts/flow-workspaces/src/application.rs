use crate::infrastructure::Store;
use onion_identity::application::IdentityService;
use onion_platform::{auth::AuthUser, backplane::Backplane};
use std::sync::Arc;
mod comments;
mod cycles;
mod fields;
pub mod github;
pub mod github_webhook;
mod insights;
mod task_create;
pub use github::from_env as github_from_env;
pub use github::webhook_secret_from_env as github_webhook_secret_from_env;
mod task_events;
mod task_update;
pub struct Workspaces {
    pub files: onion_cdn::file_links::FileLinks,
    pub inbox: onion_notifications::application::Inbox,
    pub identity: Arc<IdentityService>,
    pub store: Store,
    pub backplane: Arc<Backplane>,
    pub github: Option<onion_platform::github::Client>,
}
use crate::domain::{statuses::Error, Caller, DayError, LineChange};
impl Caller {
    pub fn for_user(business: i64, u: &AuthUser) -> Self {
        let admin = u
            .effective_access
            .as_ref()
            .is_some_and(|a| a.is_owner || a.is_admin);
        Self {
            business,
            user: u.user_id,
            admin,
            team: admin || u.has_app_permission("flow", "flow:team:manage"),
        }
    }
}
impl Workspaces {
    pub async fn task_event(&self, c: Caller, p: i64, id: i64, kind: &str) {
        self.task_topics(c, p, id, kind).await;
        if kind == "task.updated" {
            self.backplane
                .publish_as(
                    &format!("business:{}", c.business),
                    "business.task_updated",
                    id,
                    c.user,
                )
                .await;
        }
    }
    pub async fn task_topics(&self, c: Caller, p: i64, id: i64, kind: &str) {
        self.backplane
            .publish_as(&format!("task:{id}"), kind, id, c.user)
            .await;
        if p != 0 {
            self.backplane
                .publish_as(&format!("project:{p}"), kind, id, c.user)
                .await;
        }
    }
    pub async fn change_line(
        &self,
        caller: Caller,
        change: LineChange,
    ) -> Result<Option<crate::old::WorkDayLine>, DayError> {
        let (saved, previous) = self.store.write_line(caller, change).await?;
        self.backplane
            .invalidate(&[format!("cache:hr_time:{}:*", caller.business)])
            .await;
        let next = saved.as_ref().and_then(|l| l.task_id);
        for task in previous
            .into_iter()
            .chain(next.filter(|_| next != previous))
        {
            if let Err(e) = self.store.recalculate(caller, task).await {
                eprintln!("Flow task hours recalculation failed: {e}")
            }
        }
        Ok(saved)
    }
    pub async fn admin(&self, b: i64, id: i64, u: &AuthUser) -> bool {
        let bypass = u
            .effective_access
            .as_ref()
            .is_some_and(|a| a.is_admin || a.is_owner);
        self.store
            .admin(b, id, u.user_id, bypass)
            .await
            .unwrap_or(false)
    }
    pub async fn invalidate(&self, b: i64) {
        self.backplane
            .invalidate(&[format!("cache:workspaces:{b}:*")])
            .await;
    }
    pub async fn my_board(&self, c: Caller) -> sqlx::Result<(i64, i64)> {
        let workspace = self.store.personal(c.business, c.user).await?;
        let (id, changed) = self.store.my_board(c, workspace).await?;
        if changed {
            self.invalidate(c.business).await
        }
        Ok((id, workspace))
    }
    pub async fn archive_project(&self, b: i64, id: i64, restore: bool) -> Result<(), Error> {
        let result = self.store.archive_project(b, id, restore).await;
        if result.is_ok() || !restore {
            self.invalidate(b).await
        }
        result?;
        match self.store.project_assignees(b, id).await {
            Ok(ids) => {
                let keys = ids
                    .into_iter()
                    .map(|id| format!("cache:user:{id}:*"))
                    .collect::<Vec<_>>();
                if !keys.is_empty() {
                    self.backplane.invalidate(&keys).await
                }
            }
            Err(e) => eprintln!("Flow project assignee lookup failed: {e}"),
        }
        Ok(())
    }
}

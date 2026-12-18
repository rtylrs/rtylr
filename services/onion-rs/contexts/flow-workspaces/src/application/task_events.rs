use super::{Caller, Workspaces};
use crate::domain::statuses::TaskNotice;
use onion_notifications::domain::{Event, Resolution};
impl Workspaces {
    async fn notify_status(&self, c: Caller, t: &TaskNotice, user: i64, status: Option<&str>) {
        if user <= 0 || user == c.user {
            return;
        }
        let (event, title) = if status.is_some() {
            ("flow.task.status_changed", "Task status changed".to_owned())
        } else {
            (
                "flow.task.unblocked",
                format!("T-{} is no longer blocked", t.id),
            )
        };
        self.notify_task(c, t, user, event, title, status.unwrap_or_default())
            .await;
    }
    pub(super) async fn notify_task(
        &self,
        c: Caller,
        t: &TaskNotice,
        user: i64,
        event: &str,
        title: String,
        body: &str,
    ) -> bool {
        let event = Event {
            needs_action: matches!(event, "flow.task.mentioned" | "flow.task.assigned"),
            business: c.business,
            actor: c.user,
            app: "flow".into(),
            event: event.into(),
            subject_type: "task".into(),
            subject_id: t.id,
            subject_title: t.title.clone(),
            title,
            body: body.into(),
            link: format!("/flow/task/{}", t.id),
            context: t.context.clone(),
            color: t.color.clone(),
            ..Default::default()
        };
        match self.inbox.notify(&event, vec![user]).await {
            Ok(count) => count > 0,
            Err(e) => {
                eprintln!("Flow task notification failed: {e}");
                false
            }
        }
    }
    pub async fn unblocked(&self, c: Caller, blockers: Vec<i64>) {
        if blockers.is_empty() {
            return;
        }
        let ids = match self.store.unblocked_ids(c.business, blockers).await {
            Ok(ids) => ids,
            Err(e) => {
                eprintln!("Flow dependency lookup failed: {e}");
                return;
            }
        };
        for id in ids {
            let Ok(t) = self.store.task_notice(c.business, id).await else {
                continue;
            };
            self.backplane
                .publish_as(&format!("task:{id}"), "task.updated", id, c.user)
                .await;
            if t.project > 0 {
                self.backplane
                    .publish_as(
                        &format!("project:{}", t.project),
                        "task.updated",
                        id,
                        c.user,
                    )
                    .await
            }
            self.notify_status(c, &t, t.assignee, None).await;
        }
    }
    pub async fn status_changed(&self, c: Caller, id: i64, status: &str) {
        if matches!(status, "done" | "cancelled") {
            if let Err(e) = self
                .inbox
                .resolve(Resolution {
                    business: c.business,
                    app: "flow",
                    subject_type: "task",
                    id,
                    user: None,
                    event: None,
                })
                .await
            {
                eprintln!("Flow notification resolution failed: {e}")
            }
        }
        let Ok(t) = self.store.task_notice(c.business, id).await else {
            return;
        };
        let followers = match self.store.task_followers(c.business, &t, true).await {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Flow follower lookup failed: {e}");
                return;
            }
        };
        for user in followers {
            if user == c.user {
                continue;
            }
            if user != t.assignee && !self.reader(c, user, id).await {
                continue;
            }
            self.notify_status(c, &t, user, Some(status)).await;
        }
    }
    pub async fn reader(&self, c: Caller, user: i64, id: i64) -> bool {
        if user == c.user {
            return self.store.task_visible(c, id).await;
        }
        let Ok(access) = self.identity.effective_access(c.business, user).await else {
            return false;
        };
        let admin = access.is_owner || access.is_admin;
        let team = admin
            || access.apps.iter().any(|a| {
                a.app_id == "flow" && a.permissions.iter().any(|p| p == "flow:team:manage")
            });
        self.store
            .task_visible(
                Caller {
                    business: c.business,
                    user,
                    admin,
                    team,
                },
                id,
            )
            .await
    }
}

use super::{Caller, Workspaces};
use crate::domain::statuses::TaskNotice;
use onion_notifications::domain::{Event, Resolution, Resolutions};
use onion_platform::{auth::AuthUser, authorization::APP_FLOW};
use std::collections::{BTreeSet, HashSet};
impl Workspaces {
    /// Announces the task that CRM made for a follow-up, which is saved. Its assignee may have no
    /// access to Work, and then hears nothing from here.
    pub async fn follow_up_created(&self, b: i64, actor: i64, crm_task: i64) -> Result<(), String> {
        let text = |e: sqlx::Error| e.to_string();
        let work = onion_follow_ups::work_of(&self.store.0, b, crm_task);
        let Some(id) = work.await.map_err(text)? else {
            return Ok(());
        };
        let t = self.store.task_notice(b, id).await.map_err(text)?;
        let c = Caller {
            business: b,
            user: actor,
            admin: false,
            team: false,
        };
        self.store.record_created(c, &[id]).await;
        self.invalidate(b).await;
        self.invalidate_people([t.assignee].into_iter()).await;
        self.task_event(c, t.project, id, "task.created").await;
        self.backplane
            .publish_as(&format!("business:{b}"), "business.task_created", id, actor)
            .await;
        let opens_work = |u: &AuthUser| {
            u.has_app_permission(APP_FLOW, "flow:tasks:view") && u.has_any_app_scope(APP_FLOW)
        };
        if t.assignee == actor
            || !self
                .identity
                .allowed_users(b, &[t.assignee], opens_work)
                .await?
                .is_empty()
        {
            self.assignment(c, &t, 0).await;
        }
        Ok(())
    }
    /// Clears the notifications of tasks whose follow-ups CRM finished or deleted. A task that is
    /// still to do was kept for what people added to it, so only its assignment is cleared.
    pub async fn follow_ups_closed(&self, business: i64, tasks: &[i64]) -> Result<(), String> {
        if tasks.is_empty() {
            return Ok(());
        }
        let open = onion_follow_ups::open_tasks(&self.store.0, business, tasks);
        let open = open.await.map_err(|e| e.to_string())?;
        let gone = tasks.iter().filter(|id| !open.contains(id));
        let gone: Vec<_> = gone.map(|id| (*id, None)).collect();
        let (app, subject_type) = ("flow", "task");
        self.inbox
            .resolve_many(Resolutions {
                business,
                app,
                subject_type,
                subjects: &gone,
                event: "",
            })
            .await?;
        for id in open {
            let kept = Resolution {
                business,
                app,
                subject_type,
                id,
                user: None,
                event: Some("flow.task.assigned"),
            };
            self.inbox.resolve(kept).await?;
        }
        Ok(())
    }
    pub(super) fn task_notification(
        c: Caller,
        t: &TaskNotice,
        event: &str,
        title: String,
        body: &str,
    ) -> Event {
        Event {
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
        }
    }
    /// Tells these users about the task, except the caller. Returns who has a new
    /// notification in their inbox.
    pub(super) async fn notify_task(
        &self,
        c: Caller,
        t: &TaskNotice,
        users: Vec<i64>,
        event: &str,
        title: String,
        body: &str,
    ) -> Vec<i64> {
        if users.is_empty() {
            return users;
        }
        let event = Self::task_notification(c, t, event, title, body);
        match self.inbox.notify(&event, users).await {
            Ok(reached) => reached,
            Err(e) => {
                eprintln!("Flow task notification failed: {e}");
                Vec::new()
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
            let title = format!("T-{id} is no longer blocked");
            self.notify_task(c, &t, vec![t.assignee], "flow.task.unblocked", title, "")
                .await;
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
        let others = || followers.iter().copied().filter(|user| *user != c.user);
        let readers = self
            .readers(c, others().filter(|user| *user != t.assignee), id)
            .await;
        let told = others()
            .filter(|user| *user == t.assignee || readers.contains(user))
            .collect();
        self.notify_task(
            c,
            &t,
            told,
            "flow.task.status_changed",
            "Task status changed".into(),
            status,
        )
        .await;
    }
    /// Which of `users` can open the task.
    pub async fn readers(
        &self,
        c: Caller,
        users: impl IntoIterator<Item = i64>,
        id: i64,
    ) -> HashSet<i64> {
        let mut users = users.into_iter().collect::<BTreeSet<_>>();
        let mut readers = HashSet::new();
        if users.remove(&c.user) && self.store.task_visible(c, id).await {
            readers.insert(c.user);
        }
        if let Ok(others) = self.other_readers(c, users, id).await {
            readers.extend(others);
        }
        readers
    }
    async fn other_readers(
        &self,
        c: Caller,
        mut users: BTreeSet<i64>,
        id: i64,
    ) -> sqlx::Result<HashSet<i64>> {
        let active = self.store.contacts(c.business, users.clone()).await?;
        users.retain(|user| active.contains_key(user));
        if users.is_empty() {
            return Ok(HashSet::new());
        }
        let audience = self.store.task_audience(c.business, &users, id).await?;
        let mut readers = audience.readers;
        for (user, always) in self
            .store
            .possible_team_managers(c.business, &audience.team_only)
            .await?
        {
            if always {
                readers.insert(user);
                continue;
            }
            let Ok(access) = self.identity.effective_access(c.business, user).await else {
                continue;
            };
            if access.is_owner
                || access.is_admin
                || access.apps.iter().any(|a| {
                    a.app_id == "flow" && a.permissions.iter().any(|p| p == "flow:team:manage")
                })
            {
                readers.insert(user);
            }
        }
        Ok(readers)
    }
}

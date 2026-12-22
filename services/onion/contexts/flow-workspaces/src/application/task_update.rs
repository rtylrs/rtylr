use super::{Caller, Workspaces};
use crate::domain::{fields::Error, statuses::TaskNotice};
use onion_notifications::domain::Resolution;
use voxie_contracts::contracts::flow::task::v2::types::UpdateTaskBody;
const ASSIGNED: &str = "flow.task.assigned";
const ASSIGNED_TITLE: &str = "Assigned to you";
impl Workspaces {
    /// Like `assignment` for new tasks, telling each person about all of theirs at once.
    pub(super) async fn assignments(&self, c: Caller, tasks: &[TaskNotice]) {
        let mut people = std::collections::BTreeMap::<i64, Vec<&TaskNotice>>::new();
        for t in tasks.iter().filter(|t| t.assignee > 0) {
            self.backplane
                .publish_as(
                    &format!("user:{}", t.assignee),
                    "task.updated",
                    t.id,
                    c.user,
                )
                .await;
            people.entry(t.assignee).or_default().push(t);
        }
        let follows: Vec<_> = people
            .iter()
            .flat_map(|(user, tasks)| tasks.iter().map(|t| (t.id, *user)))
            .collect();
        self.store.follow(c.business, &follows, "assignee").await;
        people.remove(&c.user);
        for (user, tasks) in people {
            for tasks in tasks.chunks(500) {
                let events: Vec<_> = tasks
                    .iter()
                    .map(|t| Self::task_notification(c, t, ASSIGNED, ASSIGNED_TITLE.into(), ""))
                    .collect();
                if let Err(e) = self.inbox.notify_each(&events, user).await {
                    eprintln!("Flow assignments were not sent together: {e}");
                    // One task that cannot be announced must not stop the rest.
                    for t in tasks {
                        self.notify_task(c, t, vec![user], ASSIGNED, ASSIGNED_TITLE.into(), "")
                            .await;
                    }
                }
            }
        }
    }
    pub(super) async fn assignment(&self, c: Caller, t: &TaskNotice, previous: i64) {
        if previous == t.assignee {
            return;
        }
        for user in [previous, t.assignee].into_iter().filter(|v| *v > 0) {
            self.backplane
                .publish_as(&format!("user:{user}"), "task.updated", t.id, c.user)
                .await;
        }
        if previous > 0 {
            for event in ["flow.task.assigned", "flow.task.due_soon"] {
                if let Err(e) = self
                    .inbox
                    .resolve(Resolution {
                        business: c.business,
                        app: "flow",
                        subject_type: "task",
                        id: t.id,
                        user: Some(previous),
                        event: Some(event),
                    })
                    .await
                {
                    eprintln!("Flow assignment resolution failed: {e}")
                }
            }
        }
        if t.assignee <= 0 {
            return;
        }
        self.store
            .auto_follow(c.business, t.id, &[t.assignee], "assignee")
            .await;
        if previous > 0 {
            let mut followers = self
                .store
                .task_followers(c.business, t, true)
                .await
                .unwrap_or_default();
            followers.retain(|user| *user != c.user && *user != t.assignee);
            let readers = self.readers(c, followers.iter().copied(), t.id).await;
            followers.retain(|user| readers.contains(user));
            self.notify_task(
                c,
                t,
                followers,
                "flow.task.reassigned",
                "Task reassigned".into(),
                "",
            )
            .await;
        }
        if t.assignee != c.user {
            self.notify_task(c, t, vec![t.assignee], ASSIGNED, ASSIGNED_TITLE.into(), "")
                .await;
        }
    }
    pub async fn update_task(
        &self,
        c: Caller,
        id: i64,
        p: i64,
        f: &UpdateTaskBody,
        labels: bool,
    ) -> Result<(), Error> {
        let b = c.business;
        let old = self
            .store
            .task_page(b, c.user, &[id])
            .await?
            .pop()
            .ok_or(Error::Denied)?;
        if let Some(user) = f.assignee_id.filter(|v| *v > 0 && *v != c.user) {
            self.identity
                .effective_access(b, user)
                .await
                .map_err(|_| Error::Storage)?;
        }
        self.store.edit_task(c, id, p, f, labels).await?;
        let next = f.assignee_id.or(old.assignee_id).unwrap_or_default();
        let previous = old.assignee_id.unwrap_or_default();
        self.invalidate(b).await;
        let keys = [
            previous,
            next,
            if f.focus_pin.is_some() { c.user } else { 0 },
        ]
        .into_iter()
        .filter(|v| *v > 0)
        .map(|v| format!("cache:user:{v}:*"))
        .collect::<Vec<_>>();
        if !keys.is_empty() {
            self.backplane.invalidate(&keys).await
        }
        if f.section_id.is_some() || !f.status.is_empty() {
            let result = if let Some(section) = f.section_id.filter(|v| *v != 0) {
                self.store.set_status(c, id, section).await
            } else {
                self.store
                    .legacy_status(
                        c,
                        id,
                        if f.status.is_empty() {
                            &old.status
                        } else {
                            &f.status
                        },
                    )
                    .await
            };
            let (_, _, closed) = result.map_err(|_| Error::Storage)?;
            if closed {
                self.unblocked(c, vec![id]).await
            }
            if !f.status.is_empty() && f.status != old.status {
                self.status_changed(c, id, &f.status).await
            }
        }
        if !f.priority.is_empty() && f.priority != old.priority {
            self.store
                .edit_history(c, id, "priority_changed", &old.priority, &f.priority)
                .await;
        }
        if previous != next {
            self.store
                .edit_history(
                    c,
                    id,
                    "assignee_changed",
                    &previous.to_string(),
                    &next.to_string(),
                )
                .await;
        }
        if let Ok(t) = self.store.task_notice(b, id).await {
            if t.title != old.title {
                if let Ok(muted) = self.store.muted_members(b, p).await {
                    let mut sent = muted.into_iter().collect::<std::collections::HashSet<_>>();
                    sent.extend([c.user, t.assignee]);
                    self.keywords(c, &t, &t.title, &mut sent).await;
                }
            }
            if let Some(due) = &f.due_date {
                let value = crate::domain::hierarchy::task_date(due)
                    .ok()
                    .flatten()
                    .map(|v| v.to_string());
                if value != old.due_date {
                    let mut followers = self
                        .store
                        .task_followers(b, &t, true)
                        .await
                        .unwrap_or_default();
                    followers.retain(|user| *user != c.user);
                    let readers = self.readers(c, followers.iter().copied(), id).await;
                    followers.retain(|user| readers.contains(user));
                    self.notify_task(
                        c,
                        &t,
                        followers,
                        "flow.task.due_changed",
                        "Due date changed".into(),
                        value.as_deref().unwrap_or_default(),
                    )
                    .await;
                }
            }
            self.assignment(c, &t, previous).await;
        }
        self.store.edit_memberships(b, id, p, f).await?;
        Ok(())
    }
}

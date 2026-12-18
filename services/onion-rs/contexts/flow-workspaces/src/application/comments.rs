use super::{Caller, Workspaces};
use crate::domain::{
    comments::{contains, usernames},
    statuses::TaskNotice,
};
use onion_notifications::domain::Resolution;
use std::collections::{BTreeSet, HashSet};
impl Workspaces {
    pub(super) async fn keywords(
        &self,
        c: Caller,
        t: &TaskNotice,
        text: &str,
        sent: &mut HashSet<i64>,
    ) {
        let lower = text.to_lowercase();
        let mut tried = HashSet::new();
        for (user, word) in self
            .store
            .keyword_watchers(c.business)
            .await
            .unwrap_or_default()
        {
            if !sent.contains(&user)
                && contains(&lower, &word, false)
                && tried.insert(user)
                && self.reader(c, user, t.id).await
                && self
                    .notify_task(c, t, user, "flow.task.keyword", word, text)
                    .await
            {
                sent.insert(user);
            }
        }
    }
    pub async fn announce_comment(&self, c: Caller, t: &TaskNotice, text: &str) {
        let b = c.business;
        if let Err(e) = self
            .inbox
            .resolve(Resolution {
                business: b,
                app: "flow",
                subject_type: "task",
                id: t.id,
                user: Some(c.user),
                event: Some("flow.task.mentioned"),
            })
            .await
        {
            eprintln!("Flow mention resolution failed: {e}")
        }
        let lower = text.to_lowercase();
        let mut direct = BTreeSet::new();
        let mut group = BTreeSet::new();
        if lower.contains('@') {
            for name in usernames(&lower) {
                if let Ok(Some(id)) = self.store.mentioned_user(b, &name).await {
                    direct.insert(id);
                }
            }
            let project = contains(&lower, "project", true);
            for (id, name) in self
                .store
                .project_names(b, t.project)
                .await
                .unwrap_or_default()
            {
                if contains(&lower, name.trim(), true) {
                    direct.insert(id);
                }
                if project {
                    group.insert(id);
                }
            }
            for (name, users) in self.store.group_members(b).await.unwrap_or_default() {
                if contains(&lower, &name, true) {
                    group.extend(users)
                }
            }
        }
        self.store.auto_follow(b, t.id, c.user, "commenter").await;
        let followers = self
            .store
            .task_followers(b, t, true)
            .await
            .unwrap_or_default();
        for &user in &direct {
            self.store.auto_follow(b, t.id, user, "mentioned").await
        }
        let Ok(muted) = self.store.muted_members(b, t.project).await else {
            return;
        };
        let mut sent: HashSet<_> = muted.into_iter().collect();
        sent.insert(c.user);
        for user in direct.union(&group).copied() {
            if !sent.contains(&user)
                && self.reader(c, user, t.id).await
                && self
                    .notify_task(
                        c,
                        t,
                        user,
                        "flow.task.mentioned",
                        "You were mentioned in a task".into(),
                        text,
                    )
                    .await
            {
                sent.insert(user);
            }
        }
        self.keywords(c, t, text, &mut sent).await;
        for user in followers {
            if !sent.contains(&user) && (user == t.assignee || self.reader(c, user, t.id).await) {
                self.notify_task(
                    c,
                    t,
                    user,
                    "flow.task.commented",
                    "New comment on your task".into(),
                    text,
                )
                .await;
            }
        }
    }
}

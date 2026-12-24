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
        let watchers = self
            .store
            .keyword_watchers(c.business)
            .await
            .unwrap_or_default();
        self.keywords_from(c, t, text, sent, &watchers).await
    }
    pub(super) async fn keywords_from(
        &self,
        c: Caller,
        t: &TaskNotice,
        text: &str,
        sent: &mut HashSet<i64>,
        watchers: &[(i64, String)],
    ) {
        let lower = text.to_lowercase();
        let mut tried = HashSet::new();
        let watchers: Vec<_> = watchers
            .iter()
            .filter(|(user, word)| {
                !sent.contains(user) && contains(&lower, word, false) && tried.insert(*user)
            })
            .cloned()
            .collect();
        let readers = self.readers(c, tried, t.id).await;
        let mut words = std::collections::BTreeMap::<_, Vec<_>>::new();
        for (user, word) in watchers {
            if readers.contains(&user) {
                words.entry(word).or_default().push(user);
            }
        }
        for (word, users) in words {
            sent.extend(
                self.notify_task(c, t, users, "flow.task.keyword", word, text)
                    .await,
            );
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
            let names = usernames(&lower).into_iter().collect::<Vec<_>>();
            direct.extend(
                self.store
                    .mentioned_users(b, &names)
                    .await
                    .unwrap_or_default(),
            );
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
        self.store
            .auto_follow(b, t.id, &[c.user], "commenter")
            .await;
        let followers = self
            .store
            .task_followers(b, t, true)
            .await
            .unwrap_or_default();
        let mentioned = direct.iter().copied().collect::<Vec<_>>();
        self.store
            .auto_follow(b, t.id, &mentioned, "mentioned")
            .await;
        let Ok(muted) = self.store.muted_members(b, t.project).await else {
            return;
        };
        let mut sent: HashSet<_> = muted.into_iter().collect();
        sent.insert(c.user);
        let addressed = direct
            .union(&group)
            .copied()
            .filter(|user| !sent.contains(user))
            .collect::<Vec<_>>();
        let readers = self.readers(c, addressed.iter().copied(), t.id).await;
        let addressed = addressed
            .into_iter()
            .filter(|user| readers.contains(user))
            .collect();
        sent.extend(
            self.notify_task(
                c,
                t,
                addressed,
                "flow.task.mentioned",
                "You were mentioned in a task".into(),
                text,
            )
            .await,
        );
        self.keywords(c, t, text, &mut sent).await;
        let waiting = || {
            followers
                .iter()
                .copied()
                .filter(|user| !sent.contains(user))
        };
        let readers = self
            .readers(c, waiting().filter(|user| *user != t.assignee), t.id)
            .await;
        let waiting = waiting()
            .filter(|user| *user == t.assignee || readers.contains(user))
            .collect();
        self.notify_task(
            c,
            t,
            waiting,
            "flow.task.commented",
            "New comment on your task".into(),
            text,
        )
        .await;
    }
}

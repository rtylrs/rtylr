use super::{Caller, Workspaces};
use crate::domain::{fields::Error, hierarchy::prepare, statuses::TaskNotice};
use crate::infrastructure::{ImportRow, Imported};
use std::collections::{hash_map::Entry, BTreeSet, HashMap, HashSet};
use voxie_contracts::contracts::flow::task::v2::types::{CreateTaskRequest, FlowTask};
impl Workspaces {
    pub async fn duplicate_task(
        &self,
        c: Caller,
        id: i64,
        title: &str,
        keep: bool,
    ) -> Result<FlowTask, Error> {
        use crate::domain::{hierarchy::copy_input, relations::Edge};
        let b = c.business;
        let source = self.store.detail_tasks(b, c.user, id).await?;
        let src = source.first().ok_or(Error::Storage)?;
        let (_, w) = self.store.parent_scope(b, id).await?;
        let mut input = copy_input(src, keep, None);
        if !title.is_empty() {
            input.title = title.into()
        }
        let mut copied = self.create_task(c, w, input).await?;
        self.store
            .attach_new_task(b, &mut copied, src.milestone_id, None, None)
            .await;
        if src.parent_task_id.is_none() {
            for child in source.iter().skip(1) {
                if let Err(e) = self
                    .add_task(c, w, copy_input(child, keep, Some(copied.id)))
                    .await
                {
                    eprintln!("Flow duplicate subtask failed: {e:?}")
                }
            }
        }
        let edge =
            Edge::new(copied.id, id, "clones".into(), "outward").map_err(|_| Error::Storage)?;
        match self.store.add_edge(c, &edge, false).await {
            Ok(_) => self.store.relation_activity(c, &edge, true).await,
            Err(e) => eprintln!("Flow clone link failed: {e:?}"),
        }
        if let Ok(mut tasks) = self.store.detail_tasks(b, c.user, copied.id).await {
            if let Some(task) = tasks.first_mut() {
                task.assignee_name = copied.assignee_name;
                task.assignee_initials = copied.assignee_initials;
                return Ok(tasks.remove(0));
            }
        }
        Ok(copied)
    }
    pub async fn check_import(&self, c: Caller, p: i64) -> Result<(), Error> {
        if self
            .store
            .project(c.business, p)
            .await?
            .archived_at
            .is_some()
        {
            return Err(Error::Conflict(
                "This project is in the recycle bin. Restore it to add tasks.",
            ));
        }
        let fields = self.store.fields(c, p).await?;
        self.field_writes(c, &fields, vec![], true).await?;
        Ok(())
    }
    /// Creates the tasks in order. If one fails, the tasks before it stay and
    /// their count is returned.
    pub async fn import_rows(
        &self,
        c: Caller,
        mut rows: Vec<ImportRow>,
    ) -> Result<Vec<i64>, usize> {
        let b = c.business;
        let Some(p) = rows.first().map(|row| row.task.project_id) else {
            return Ok(vec![]);
        };
        let fields = self.store.fields(c, p).await.map_err(|_| 0usize)?;
        let writes = self
            .field_writes(c, &fields, vec![], true)
            .await
            .map_err(|_| 0usize)?;
        let mut allowed = HashMap::from([(c.user, true)]);
        let mut refused = false;
        for index in 0..rows.len() {
            let Some(user) = rows[index].task.assignee_id.filter(|v| *v > 0) else {
                continue;
            };
            if let Entry::Vacant(known) = allowed.entry(user) {
                known.insert(self.identity.effective_access(b, user).await.is_ok());
            }
            if !allowed[&user] {
                rows.truncate(index);
                refused = true;
                break;
            }
        }
        let result = self.store.import_tasks(c, p, &rows, writes).await;
        self.invalidate(b).await;
        let done = result.map_err(|_| 0usize)?;
        let assignees: BTreeSet<_> = done.parents.iter().map(|(_, user)| *user).collect();
        let keys: Vec<_> = assignees
            .into_iter()
            .filter(|user| *user > 0)
            .map(|user| format!("cache:user:{user}:*"))
            .collect();
        if !keys.is_empty() {
            self.backplane.invalidate(&keys).await;
        }
        self.announce_import(c, p, &rows, &done).await;
        let ids: Vec<_> = done.parents.iter().map(|(id, _)| *id).collect();
        if refused || done.stopped {
            return Err(ids.len());
        }
        Ok(ids)
    }
    async fn announce_import(&self, c: Caller, p: i64, rows: &[ImportRow], done: &Imported) {
        let Some((first, _)) = done.parents.first() else {
            return;
        };
        let project = self.store.task_notice(c.business, *first).await;
        let muted = self.store.muted_members(c.business, p).await;
        let watchers = self
            .store
            .keyword_watchers(c.business)
            .await
            .unwrap_or_default();
        let parents = done.parents.iter().zip(rows);
        let parents = parents.map(|((id, assignee), row)| (*id, *assignee, &row.task.title));
        let subtasks = done.subtasks.iter().map(|(id, title)| (*id, 0, title));
        let mut tasks: Vec<_> = parents.chain(subtasks).collect();
        tasks.sort_unstable_by_key(|(id, _, _)| *id);
        if let Ok(project) = project {
            for (id, assignee, title) in tasks {
                let notice = TaskNotice {
                    id,
                    project: p,
                    assignee,
                    reporter: c.user,
                    title: title.clone(),
                    context: project.context.clone(),
                    color: project.color.clone(),
                };
                if let Ok(muted) = &muted {
                    let mut sent: HashSet<_> = muted.iter().copied().collect();
                    sent.extend([c.user, assignee]);
                    self.keywords_from(c, &notice, title, &mut sent, &watchers)
                        .await;
                }
                self.assignment(c, &notice, 0).await;
            }
        }
        for (id, _) in &done.parents {
            self.task_event(c, p, *id, "task.created").await;
        }
    }
    pub async fn create_task(
        &self,
        c: Caller,
        w: i64,
        f: CreateTaskRequest,
    ) -> Result<FlowTask, Error> {
        let b = c.business;
        let id = self.add_task(c, w, f).await?;
        let mut tasks = self.store.detail_tasks(b, c.user, id).await?;
        let task = tasks.first_mut().ok_or(Error::Storage)?;
        if let Some(user) = task.assignee_id {
            let (name, _) = self
                .store
                .contact(b, user)
                .await
                .map_err(|_| Error::Storage)?
                .unwrap_or_default();
            task.assignee_initials = crate::domain::task_initials(&name);
            task.assignee_name = name;
        }
        Ok(tasks.remove(0))
    }
    /// Creates the task, tells the people concerned and returns its ID.
    async fn add_task(&self, c: Caller, w: i64, mut f: CreateTaskRequest) -> Result<i64, Error> {
        let b = c.business;
        if f.project_id == 0 {
            f.project_id = self.my_board(c).await?.0
        }
        let fields = self.store.fields(c, f.project_id).await?;
        let writes = self
            .field_writes(c, &fields, std::mem::take(&mut f.field_values), true)
            .await?;
        prepare(&mut f).map_err(|v| Error::Invalid(v.into()))?;
        if let Some(user) = f.assignee_id.filter(|v| *v > 0 && *v != c.user) {
            self.identity
                .effective_access(b, user)
                .await
                .map_err(|_| Error::Storage)?;
        }
        let result = self.store.insert_task(c, w, &f, writes).await;
        self.invalidate(b).await;
        let id = result?;
        if let Some(user) = f.assignee_id.filter(|v| *v > 0) {
            self.backplane
                .invalidate(&[format!("cache:user:{user}:*")])
                .await;
        }
        if let Ok(t) = self.store.task_notice(b, id).await {
            if let Ok(muted) = self.store.muted_members(b, t.project).await {
                let mut sent = muted.into_iter().collect::<std::collections::HashSet<_>>();
                sent.extend([c.user, t.assignee]);
                self.keywords(c, &t, &t.title, &mut sent).await;
            }
            self.assignment(c, &t, 0).await;
        }
        Ok(id)
    }
}

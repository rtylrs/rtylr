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
        if self.store.follow_up(b, id).await? {
            return Err(Error::Conflict(
                "This task is a CRM follow-up, so it cannot be duplicated.",
            ));
        }
        let source = self.store.detail_tasks(b, c.user, id).await?;
        let src = source.first().ok_or(Error::Storage)?;
        let (_, w) = self.store.parent_scope(b, id).await?;
        let mut input = copy_input(src, keep, None);
        if !title.is_empty() {
            input.title = title.into()
        }
        let (copy, project_id, _) = self.add_task(c, w, input).await?;
        let mut copied = FlowTask {
            id: copy,
            project_id,
            ..Default::default()
        };
        self.store
            .attach_new_task(b, &mut copied, src.milestone_id, None, None)
            .await;
        if src.parent_task_id.is_none() {
            let children = source.iter().skip(1);
            let children = children.map(|child| copy_input(child, keep, Some(copy)));
            self.copy_subtasks(c, w, project_id, copy, children.collect())
                .await;
        }
        let edge = Edge::new(copy, id, "clones".into(), "outward").map_err(|_| Error::Storage)?;
        match self.store.add_edge(c, &edge, false).await {
            Ok(_) => self.store.relation_activity(c, &edge, true).await,
            Err(e) => eprintln!("Flow clone link failed: {e:?}"),
        }
        self.named_task(c, copy).await
    }
    /// Copies the subtasks together. If they cannot all be saved, each is tried by
    /// itself so one that is refused does not stop the rest.
    async fn copy_subtasks(
        &self,
        c: Caller,
        w: i64,
        p: i64,
        parent: i64,
        children: Vec<CreateTaskRequest>,
    ) {
        if children.len() > 1 {
            match self.add_subtasks(c, w, p, parent, children.clone()).await {
                Ok(()) => return,
                Err(e) => eprintln!("Flow subtasks were not copied together: {e:?}"),
            }
        }
        for child in children {
            if let Err(e) = self.add_task(c, w, child).await {
                eprintln!("Flow duplicate subtask failed: {e:?}")
            }
        }
    }
    /// Saves every subtask or, when it returns an error, none of them.
    async fn add_subtasks(
        &self,
        c: Caller,
        w: i64,
        p: i64,
        parent: i64,
        children: Vec<CreateTaskRequest>,
    ) -> Result<(), Error> {
        let b = c.business;
        let fields = self.store.fields(c, p).await?;
        let writes = self.field_writes(c, &fields, vec![], true).await?;
        let mut allowed = HashMap::from([(c.user, true)]);
        let mut tasks = Vec::with_capacity(children.len());
        for mut child in children {
            if child.project_id != p {
                return Err(Error::Storage);
            }
            prepare(&mut child).map_err(|v| Error::Invalid(v.into()))?;
            if let Some(user) = child.assignee_id.filter(|v| *v > 0) {
                if let Entry::Vacant(known) = allowed.entry(user) {
                    known.insert(self.identity.effective_access(b, user).await.is_ok());
                }
                if !allowed[&user] {
                    eprintln!("Flow duplicate subtask failed: its assignee has no access");
                    continue;
                }
            }
            tasks.push(child);
        }
        if tasks.is_empty() {
            return Ok(());
        }
        let result = self
            .store
            .insert_subtasks(c, w, p, parent, &tasks, writes)
            .await;
        self.invalidate(b).await;
        let tasks = result?.into_iter().zip(tasks);
        let tasks: Vec<_> = tasks
            .map(|(id, task)| (id, task.assignee_id.unwrap_or_default(), task.title))
            .collect();
        self.invalidate_people(tasks.iter().map(|(_, user, _)| *user))
            .await;
        self.announce_new(c, p, tasks).await;
        Ok(())
    }
    pub(super) async fn invalidate_people(&self, users: impl Iterator<Item = i64>) {
        let users: BTreeSet<_> = users.filter(|user| *user > 0).collect();
        let keys: Vec<_> = users
            .into_iter()
            .map(|user| format!("cache:user:{user}:*"))
            .collect();
        if !keys.is_empty() {
            self.backplane.invalidate(&keys).await;
        }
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
        self.invalidate_people(done.parents.iter().map(|(_, user)| *user))
            .await;
        self.announce_import(c, p, &rows, &done).await;
        let ids: Vec<_> = done.parents.iter().map(|(id, _)| *id).collect();
        if refused || done.stopped {
            return Err(ids.len());
        }
        Ok(ids)
    }
    async fn announce_import(&self, c: Caller, p: i64, rows: &[ImportRow], done: &Imported) {
        let parents = done.parents.iter().zip(rows);
        let parents = parents.map(|((id, assignee), row)| (*id, *assignee, row.task.title.clone()));
        let subtasks = done.subtasks.iter();
        let subtasks = subtasks.map(|(id, title)| (*id, 0, title.clone()));
        let mut tasks: Vec<_> = parents.chain(subtasks).collect();
        tasks.sort_unstable_by_key(|(id, _, _)| *id);
        self.announce_new(c, p, tasks).await;
        let created = done.parents.iter().flat_map(|(id, _)| {
            [format!("task:{id}"), format!("project:{p}")].map(|topic| (topic, "task.created", *id))
        });
        self.backplane.publish_all(c.user, created).await;
    }
    /// Tells the people concerned about new tasks of one project, given the ID,
    /// assignee and title of each.
    async fn announce_new(&self, c: Caller, p: i64, tasks: Vec<(i64, i64, String)>) {
        let Some((first, _, _)) = tasks.first() else {
            return;
        };
        let Ok(project) = self.store.task_notice(c.business, *first).await else {
            return;
        };
        let muted = self.store.muted_members(c.business, p).await;
        let watchers = self
            .store
            .keyword_watchers(c.business)
            .await
            .unwrap_or_default();
        let notices: Vec<_> = tasks
            .into_iter()
            .map(|(id, assignee, title)| TaskNotice {
                id,
                project: p,
                assignee,
                reporter: c.user,
                title,
                context: project.context.clone(),
                color: project.color.clone(),
            })
            .collect();
        if let Ok(muted) = &muted {
            for notice in &notices {
                let mut sent: HashSet<_> = muted.iter().copied().collect();
                sent.extend([c.user, notice.assignee]);
                self.keywords_from(c, notice, &notice.title, &mut sent, &watchers)
                    .await;
            }
        }
        self.assignments(c, &notices).await;
    }
    pub async fn create_task(
        &self,
        c: Caller,
        w: i64,
        f: CreateTaskRequest,
    ) -> Result<FlowTask, Error> {
        Ok(self.create_task_once(c, w, f).await?.0)
    }
    /// Creates the task, or returns the one an earlier create with the same
    /// client key made. The flag is true only for a new task.
    pub async fn create_task_once(
        &self,
        c: Caller,
        w: i64,
        f: CreateTaskRequest,
    ) -> Result<(FlowTask, bool), Error> {
        let (id, _, created) = self.add_task(c, w, f).await?;
        Ok((self.named_task(c, id).await?, created))
    }
    /// The task as its page shows it, with its assignee's name.
    async fn named_task(&self, c: Caller, id: i64) -> Result<FlowTask, Error> {
        let b = c.business;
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
    /// Creates the task, tells the people concerned and returns its ID, its
    /// project and whether it is new.
    async fn add_task(
        &self,
        c: Caller,
        w: i64,
        mut f: CreateTaskRequest,
    ) -> Result<(i64, i64, bool), Error> {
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
        let (id, created) = result?;
        if !created {
            return Ok((id, f.project_id, false));
        }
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
        Ok((id, f.project_id, true))
    }
}

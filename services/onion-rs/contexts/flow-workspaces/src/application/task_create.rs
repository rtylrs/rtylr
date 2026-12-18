use super::{Caller, Workspaces};
use crate::domain::{fields::Error, hierarchy::prepare};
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
                    .create_task(c, w, copy_input(child, keep, Some(copied.id)))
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
    pub async fn import_rows(
        &self,
        c: Caller,
        rows: Vec<(CreateTaskRequest, Vec<String>)>,
    ) -> Result<Vec<i64>, usize> {
        let mut ids = Vec::new();
        for (input, subs) in rows {
            let project_id = input.project_id;
            let task = self.create_task(c, 0, input).await.map_err(|_| ids.len())?;
            ids.push(task.id);
            self.task_event(c, project_id, task.id, "task.created")
                .await;
            for title in subs {
                self.create_task(
                    c,
                    0,
                    CreateTaskRequest {
                        project_id,
                        title,
                        parent_task_id: Some(task.id),
                        ..Default::default()
                    },
                )
                .await
                .map_err(|_| ids.len())?;
            }
        }
        Ok(ids)
    }
    pub async fn create_task(
        &self,
        c: Caller,
        w: i64,
        mut f: CreateTaskRequest,
    ) -> Result<FlowTask, Error> {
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
        let mut tasks = self.store.detail_tasks(b, c.user, id).await?;
        let task = tasks.first_mut().ok_or(Error::Storage)?;
        if let Some(user) = task.assignee_id {
            let (name, _) = self
                .identity
                .member_contact(b, user)
                .await
                .map_err(|_| Error::Storage)?
                .unwrap_or_default();
            task.assignee_initials = crate::domain::task_initials(&name);
            task.assignee_name = name;
        }
        if let Ok(t) = self.store.task_notice(b, id).await {
            if let Ok(muted) = self.store.muted_members(b, t.project).await {
                let mut sent = muted.into_iter().collect::<std::collections::HashSet<_>>();
                sent.extend([c.user, t.assignee]);
                self.keywords(c, &t, &t.title, &mut sent).await;
            }
            if t.assignee > 0 {
                self.backplane
                    .publish_as(&format!("user:{}", t.assignee), "task.updated", id, c.user)
                    .await;
                self.store.auto_follow(b, id, t.assignee, "assignee").await;
                if t.assignee != c.user {
                    self.notify_task(
                        c,
                        &t,
                        t.assignee,
                        "flow.task.assigned",
                        "Assigned to you".into(),
                        "",
                    )
                    .await;
                }
            }
        }
        Ok(tasks.remove(0))
    }
}

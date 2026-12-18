use super::{Caller, Workspaces};
use crate::domain::{fields::Error, hierarchy::prepare};
use voxie_contracts::contracts::flow::task::v2::types::{CreateTaskRequest, FlowTask};
impl Workspaces {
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

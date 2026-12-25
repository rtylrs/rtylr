use super::Store;
use crate::domain::releases::version_name;
use sqlx::{types::Json, Row};
use voxie_contracts::contracts::flow::task::v2::types::{FlowTask, LinkedCrmTask};
impl Store {
    pub async fn legacy_project_member(
        &self,
        c: crate::domain::Caller,
        p: i64,
    ) -> sqlx::Result<bool> {
        Ok(sqlx::query("SELECT p.id FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id
        LEFT JOIN flow_workspace_members wm ON wm.workspace_id=w.id AND wm.user_id=?
        LEFT JOIN flow_project_members pm ON pm.project_id=p.id AND pm.user_id=?
        WHERE p.id=? AND IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),w.business_id=? OR (COALESCE(w.business_id,0)=0 AND ? IN (p.owner_id,p.created_by)),p.business_id=?)
        AND (p.owner_id=? OR pm.user_id IS NOT NULL OR wm.user_id IS NOT NULL)")
        .bind(c.user).bind(c.user).bind(p).bind(c.business).bind(c.user).bind(c.business).bind(c.user).fetch_optional(&self.0).await?.is_some())
    }
    pub async fn legacy_task_ids(
        &self,
        b: i64,
        w: i64,
        f: &voxie_contracts::contracts::flow::task::v1::types::ListTasksRequest,
        page: &super::Page,
    ) -> sqlx::Result<(Vec<i64>, i64)> {
        let p = f.project_id.unwrap_or_default();
        let (column, key, order) = if p == 0 && w != 0 {
            ("workspace_id", w, "created_at DESC")
        } else {
            ("project_id", p, "sort_order,created_at")
        };
        let scope=format!(" FROM flow_tasks WHERE business_id=? AND {column}=? AND parent_task_id IS NULL AND (?='' OR status=?) AND (?='' OR priority=?) AND (? IS NULL OR assignee_id=?)");
        let count = format!("SELECT COUNT(*){scope}");
        let rows = format!("SELECT id{scope} ORDER BY {order} LIMIT ? OFFSET ?");
        let bind = |sql: &str| {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(b)
                .bind(key)
                .bind(&f.status)
                .bind(&f.status)
                .bind(&f.priority)
                .bind(&f.priority)
                .bind(f.assignee_id)
                .bind(f.assignee_id)
        };
        let first = |r: sqlx::mysql::MySqlRow| r.try_get::<i64, _>(0);
        let (total, ids) = tokio::try_join!(
            bind(&count).try_map(first).fetch_one(&self.0),
            bind(&rows)
                .bind(page.limit)
                .bind(page.offset().min(i32::MAX.into()))
                .try_map(first)
                .fetch_all(&self.0),
        )?;
        Ok((ids, total))
    }
    pub async fn task_workspaces(
        &self,
        b: i64,
        ids: &[i64],
    ) -> sqlx::Result<std::collections::HashMap<i64, i64>> {
        let rows=sqlx::query_as::<_,(i64,i64)>("SELECT t.id,t.workspace_id FROM flow_tasks t JOIN JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j ON t.id=j.tid WHERE t.business_id=?")
            .bind(Json(ids)).bind(b).fetch_all(&self.0).await?;
        Ok(rows.into_iter().collect())
    }
    pub async fn detail_tasks(&self, b: i64, user: i64, id: i64) -> sqlx::Result<Vec<FlowTask>> {
        let mut ids = vec![id];
        let children=sqlx::query_scalar::<_,i64>("SELECT id FROM flow_tasks WHERE business_id=? AND (parent_task_id=? OR epic_id=?) ORDER BY sort_order,created_at LIMIT 500")
            .bind(b).bind(id).bind(id).fetch_all(&self.0).await?;
        ids.extend(children);
        let (mut tasks, dependencies, mut values) = tokio::try_join!(
            self.task_page(b, user, &ids),
            sqlx::query_scalar("SELECT depends_on_task_id FROM flow_task_dependencies WHERE task_id=? AND business_id=? AND link_type='blocks' ORDER BY id")
                .bind(id).bind(b).fetch_all(&self.0),
            self.field_values(b, &ids),
        )?;
        let Some(task) = tasks.first_mut().filter(|t| t.id == id) else {
            return Err(sqlx::Error::RowNotFound);
        };
        task.dependencies = dependencies;
        for task in &mut tasks {
            task.field_values = values.remove(&task.id).unwrap_or_default();
            if task.id != id {
                Self::without_memberships(task)
            }
        }
        Ok(tasks)
    }
    /// The CRM task of each of these tasks that has one, by task ID.
    pub async fn crm_tasks(
        &self,
        b: i64,
        ids: &[i64],
    ) -> sqlx::Result<std::collections::HashMap<i64, LinkedCrmTask>> {
        let linked = onion_follow_ups::records(&self.0, b, ids).await?;
        let linked = linked.into_iter().map(|c| {
            let deal = c.deal.map(|(id, name)| ("deal", id, name));
            let record = deal.or(c.lead.map(|(id, name)| ("lead", id, name)));
            let (kind, id, name) = match record {
                Some((kind, id, name)) => (Some(kind.into()), Some(id), Some(name)),
                None => (None, None, None),
            };
            let task = LinkedCrmTask {
                id: c.id,
                r#type: c.kind,
                record_kind: kind,
                record_id: id,
                record_name: name,
            };
            (c.work, task)
        });
        Ok(linked.collect())
    }
    /// Whether a CRM task of this business is linked to the task.
    pub async fn follow_up(&self, b: i64, id: i64) -> sqlx::Result<bool> {
        onion_follow_ups::linked(&mut *self.0.acquire().await?, b, id).await
    }
    pub fn without_memberships(task: &mut FlowTask) {
        task.cycle_id = None;
        task.cycle_name.clear();
        task.plan_rank = None;
        task.story_points = None;
        task.milestone_id = None;
        task.pr_checks_state = None;
        task.released_version = None;
        task.released_as_version = None;
        task.released_at = None;
    }
    pub async fn search_tasks(
        &self,
        c: crate::domain::Caller,
        w: Option<i64>,
        term: &str,
        page: &super::Page,
    ) -> sqlx::Result<(Vec<FlowTask>, i64)> {
        let query = onion_platform::search::prefix(term);
        if query.is_empty() {
            return Ok((vec![], 0));
        }
        let scope=" FROM flow_tasks t WHERE t.business_id=? AND t.archived=FALSE AND MATCH(t.title,t.description) AGAINST (? IN BOOLEAN MODE)
            AND (t.workspace_id=? OR (? IS NULL AND EXISTS(SELECT 1 FROM flow_projects p WHERE p.id=t.project_id AND (p.created_by=? OR p.owner_id=? OR EXISTS(SELECT 1 FROM flow_project_members m WHERE m.project_id=p.id AND m.user_id=?)))))";
        let count = format!("SELECT COUNT(*){scope}");
        let rows = format!("SELECT t.id{scope} ORDER BY t.updated_at DESC LIMIT ? OFFSET ?");
        let bind = |sql: &str| {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(c.business)
                .bind(&query)
                .bind(w)
                .bind(w)
                .bind(c.user)
                .bind(c.user)
                .bind(c.user)
        };
        let first = |r: sqlx::mysql::MySqlRow| r.try_get::<i64, _>(0);
        let (total, ids) = tokio::try_join!(
            bind(&count).try_map(first).fetch_one(&self.0),
            bind(&rows)
                .bind(page.limit)
                .bind(page.offset().min(i32::MAX.into()))
                .try_map(first)
                .fetch_all(&self.0),
        )?;
        let tasks = self
            .task_page(c.business, c.user, &ids)
            .await?
            .into_iter()
            .map(|t| FlowTask {
                id: t.id,
                identifier: t.identifier,
                project_id: t.project_id,
                owner_id: t.owner_id,
                parent_task_id: t.parent_task_id,
                section_id: t.section_id,
                title: t.title,
                description: t.description,
                status: t.status,
                priority: t.priority,
                assignee_id: t.assignee_id,
                reporter_id: t.reporter_id,
                due_date: t.due_date,
                start_date: t.start_date,
                completed_at: t.completed_at,
                estimated_hours: t.estimated_hours,
                actual_hours: t.actual_hours,
                sort_order: t.sort_order,
                labels: t.labels,
                archived: t.archived,
                created_at: t.created_at,
                updated_at: t.updated_at,
                task_type: "task".into(),
                blocked: t.blocked,
                blocker_count: t.blocker_count,
                story_points: t.story_points,
                milestone_id: t.milestone_id,
                cycle_id: t.cycle_id,
                cycle_name: t.cycle_name,
                plan_rank: t.plan_rank,
                ..Default::default()
            })
            .collect();
        Ok((tasks, total))
    }
    pub async fn task_page(&self, b: i64, user: i64, ids: &[i64]) -> sqlx::Result<Vec<FlowTask>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        sqlx::query("WITH page AS (SELECT * FROM JSON_TABLE(?,'$[*]' COLUMNS(pos FOR ORDINALITY,tid BIGINT PATH '$')) j),
        cycles AS (
          SELECT ct.task_id,cy.id,cy.name,ct.sort_rank,ROW_NUMBER() OVER (PARTITION BY ct.task_id ORDER BY (COALESCE(cy.status,'upcoming')<>'completed') DESC,cy.id DESC) rn
          FROM page JOIN flow_cycle_tasks ct ON ct.task_id=page.tid JOIN flow_cycles cy ON cy.id=ct.cycle_id
          JOIN flow_tasks t ON t.id=ct.task_id AND t.business_id=cy.business_id LEFT JOIN flow_statuses fs ON fs.id=t.status_id AND fs.project_id=t.project_id
          WHERE cy.business_id=? AND (COALESCE(cy.status,'upcoming')<>'completed' OR COALESCE(fs.bucket,t.status) IN ('done','cancelled'))
        ), checks AS (
          SELECT l.task_id,MAX(CASE WHEN ch.status<>'completed' THEN 2 WHEN ch.conclusion IN ('failure','cancelled','timed_out','action_required','startup_failure') THEN 3 ELSE 1 END) severity
          FROM page JOIN flow_task_links l ON l.task_id=page.tid AND l.business_id=? AND l.kind='github_pr'
          JOIN flow_github_pull_requests pr ON pr.business_id=l.business_id AND pr.state IN ('open','draft') AND CONCAT(pr.repo_full_name,'#',pr.number)=l.ref
          AND pr.repo_full_name=LEFT(l.ref,GREATEST(CHAR_LENGTH(l.ref)-CHAR_LENGTH(SUBSTRING_INDEX(l.ref,'#',-1))-1,0))
          JOIN flow_github_checks ch ON ch.business_id=pr.business_id AND ch.repository_id=pr.repository_id AND ch.head_sha=pr.head_sha GROUP BY l.task_id
        )
        SELECT t.id,t.project_id,t.owner_id,t.parent_task_id,t.title,COALESCE(t.description,''),COALESCE(t.status,'todo'),t.status_id,COALESCE(fs.name,''),COALESCE(fs.color,''),COALESCE(t.priority,'none'),t.assignee_id,t.reporter_id,
        DATE_FORMAT(t.due_date,'%Y-%m-%d'),DATE_FORMAT(t.start_date,'%Y-%m-%d'),DATE_FORMAT(t.completed_at,'%Y-%m-%dT%H:%i:%sZ'),CAST(t.estimated_hours AS DOUBLE),CAST(t.actual_hours AS DOUBLE),t.sort_order,t.labels,
        COALESCE(DATE_FORMAT(t.created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(DATE_FORMAT(t.updated_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z'),COALESCE(p.name,''),COALESCE(p.color,''),
        (SELECT COUNT(*) FROM flow_tasks st WHERE st.parent_task_id=t.id),(SELECT COUNT(*) FROM flow_tasks st WHERE st.parent_task_id=t.id AND st.status='done'),
        (SELECT COUNT(*) FROM flow_task_comments c WHERE c.task_id=t.id),(SELECT COUNT(*) FROM flow_task_attachments a WHERE a.task_id=t.id),
        t.section_id,cy.id,cy.name,IF(cy.id IS NULL,t.backlog_rank,cy.sort_rank),(SELECT MIN(milestone_id) FROM flow_milestone_tasks WHERE task_id=t.id),t.archived,t.effort_minutes,t.story_points,COALESCE(t.waiting_on,''),COALESCE(t.decision_note,''),
        EXISTS(SELECT 1 FROM flow_task_focus_pins fp WHERE fp.task_id=t.id AND fp.business_id=t.business_id AND fp.user_id=?),
        (SELECT COUNT(*) FROM flow_task_dependencies d JOIN flow_tasks bt ON bt.id=d.depends_on_task_id AND bt.business_id=d.business_id LEFT JOIN flow_statuses bs ON bs.id=bt.status_id WHERE d.task_id=t.id AND d.business_id=t.business_id AND d.link_type='blocks' AND COALESCE(bs.bucket,bt.status,'todo') NOT IN ('done','cancelled')),
        CASE ch.severity WHEN 3 THEN 'failing' WHEN 2 THEN 'running' WHEN 1 THEN 'passing' END,NULLIF(rel.version,''),DATE_FORMAT(rel.released_at,'%Y-%m-%dT%H:%i:%sZ'),
        COALESCE(NULLIF(t.task_type,''),'task'),ep.id,COALESCE(ep.title,''),COALESCE(IF(t.task_type='epic',t.epic_color,ep.epic_color),'')
        FROM page JOIN flow_tasks t ON t.id=page.tid AND t.business_id=?
        LEFT JOIN flow_projects p ON p.id=t.project_id LEFT JOIN flow_statuses fs ON fs.id=t.status_id
        LEFT JOIN flow_tasks pt ON pt.id=t.parent_task_id AND pt.business_id=t.business_id
        LEFT JOIN flow_tasks ep ON ep.id=COALESCE(t.epic_id,pt.epic_id) AND ep.business_id=t.business_id AND ep.task_type='epic'
        LEFT JOIN cycles cy ON cy.task_id=t.id AND cy.rn=1 LEFT JOIN checks ch ON ch.task_id=t.id
        LEFT JOIN flow_release_tasks rt ON rt.task_id=t.id AND rt.business_id=t.business_id LEFT JOIN flow_releases rel ON rel.id=rt.release_id AND rel.business_id=t.business_id ORDER BY page.pos")
        .bind(Json(ids)).bind(b).bind(b).bind(user).bind(b).try_map(decode).fetch_all(&self.0).await
    }
}
fn decode(r: sqlx::mysql::MySqlRow) -> sqlx::Result<FlowTask> {
    let id: i64 = r.try_get(0)?;
    let count = |i: usize| {
        r.try_get::<i64, _>(i)
            .map(|v| v.min(i32::MAX.into()) as i32)
    };
    let blocker_count = count(39)?;
    let released_version: Option<String> = r.try_get(41)?;
    Ok(FlowTask {
        id,
        identifier: format!("T-{id}"),
        project_id: r.try_get(1)?,
        owner_id: r.try_get(2)?,
        parent_task_id: r.try_get(3)?,
        title: r.try_get(4)?,
        description: r.try_get(5)?,
        status: r.try_get(6)?,
        status_id: r.try_get(7)?,
        status_name: r.try_get(8)?,
        status_color: r.try_get(9)?,
        priority: r.try_get(10)?,
        assignee_id: r.try_get(11)?,
        reporter_id: r.try_get(12)?,
        due_date: r.try_get(13)?,
        start_date: r.try_get(14)?,
        completed_at: r.try_get(15)?,
        estimated_hours: r.try_get(16)?,
        actual_hours: r.try_get(17)?,
        sort_order: r.try_get::<Option<i32>, _>(18)?.unwrap_or_default().into(),
        labels: r
            .try_get::<Option<Json<Vec<i64>>>, _>(19)?
            .map(|v| v.0)
            .unwrap_or_default(),
        created_at: r.try_get(20)?,
        updated_at: r.try_get(21)?,
        project_name: r.try_get(22)?,
        project_color: r.try_get(23)?,
        subtask_count: count(24)?,
        completed_subtasks: count(25)?,
        comment_count: count(26)?,
        attachment_count: count(27)?,
        section_id: r.try_get(28)?,
        cycle_id: r.try_get(29)?,
        cycle_name: r.try_get::<Option<String>, _>(30)?.unwrap_or_default(),
        plan_rank: r.try_get(31)?,
        milestone_id: r.try_get(32)?,
        archived: r.try_get::<Option<bool>, _>(33)?.unwrap_or(false),
        effort_minutes: r.try_get(34)?,
        story_points: r.try_get(35)?,
        waiting_on: r.try_get(36)?,
        decision_note: r.try_get(37)?,
        focus_pin: r.try_get(38)?,
        blocker_count,
        blocked: blocker_count > 0,
        pr_checks_state: r.try_get(40)?,
        released_as_version: released_version.as_deref().map(version_name),
        released_at: r.try_get(42)?,
        released_version,
        task_type: r.try_get(43)?,
        epic_id: r.try_get(44)?,
        epic_title: r.try_get(45)?,
        epic_color: r.try_get(46)?,
        ..Default::default()
    })
}

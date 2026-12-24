use super::Store;
use onion_hr_leave::{application::LeaveRepository, infrastructure::SqlxLeaveRepository};
use sqlx::types::Json;
use std::collections::{BTreeSet, HashMap, HashSet};
use voxie_contracts::contracts::flow::{
    presence::v1::types::{GetPresenceResponse, PresenceEntry},
    profile::v1::types::ProfileProject,
};
#[derive(Default)]
pub struct Audience {
    pub readers: HashSet<i64>,
    pub team_only: BTreeSet<i64>,
}
impl Store {
    /// Name and email of each user with active access to the business; anyone else is absent.
    /// Applies the same rule as `IdentityService::member_contact`, for a whole list at once.
    pub async fn contacts(
        &self,
        b: i64,
        users: impl IntoIterator<Item = i64>,
    ) -> sqlx::Result<HashMap<i64, (String, String)>> {
        let users = users
            .into_iter()
            .filter(|user| *user > 0)
            .collect::<BTreeSet<_>>();
        if users.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query_as::<_, (i64, String, String)>(
            "SELECT u.id,COALESCE(u.full_name,''),u.email
            FROM JSON_TABLE(?,'$[*]' COLUMNS(uid BIGINT PATH '$')) j JOIN users u ON u.id=j.uid
            JOIN user_provisioning_states s ON s.user_id=u.id AND s.state='active' JOIN businesses b ON b.id=?
            WHERE b.owner_id=u.id OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id)",
        )
        .bind(Json(users))
        .bind(b)
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, email)| (id, (name, email)))
            .collect())
    }
    pub async fn contact(&self, b: i64, user: i64) -> sqlx::Result<Option<(String, String)>> {
        Ok(self.contacts(b, [user]).await?.remove(&user))
    }
    /// Who of `users` can open the task without the team permission, and who only could with it.
    pub async fn task_audience(
        &self,
        b: i64,
        users: &BTreeSet<i64>,
        id: i64,
    ) -> sqlx::Result<Audience> {
        let mut audience = Audience::default();
        let Some(task) = sqlx::query_as::<_, (i64, i64, i64, i64, i64, Option<i64>, Option<i64>)>(
            "SELECT t.project_id,t.workspace_id,t.owner_id,t.business_id,COALESCE(w.business_id,0),w.owner_id,t.assignee_id
            FROM flow_tasks t LEFT JOIN flow_workspaces w ON w.id=t.workspace_id WHERE t.id=? AND t.business_id IN (0,?)",
        )
        .bind(id)
        .bind(b)
        .fetch_optional(&self.0)
        .await?
        else {
            return Ok(audience);
        };
        let (project, workspace, owner, stamp, workspace_business, workspace_owner, assignee) =
            task;
        if project == 0 {
            let tenant = if stamp == 0 {
                workspace_business
            } else {
                stamp
            };
            let members = if workspace == 0 {
                HashSet::from([owner])
            } else {
                self.workspace_people(workspace, workspace_owner).await?
            };
            audience.readers = users
                .iter()
                .copied()
                .filter(|user| members.contains(user))
                .filter(|user| tenant == b || (tenant == 0 && owner == *user))
                .collect();
            return Ok(audience);
        }
        let Some((owner, creator, personal, workspace, tenant, system)) =
            sqlx::query_as::<_, (i64, i64, bool, i64, i64, Option<String>)>(
                "SELECT p.owner_id,p.created_by,p.is_personal,p.workspace_id,
                CAST(IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),COALESCE(w.business_id,0),p.business_id) AS SIGNED),p.system_key
                FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id WHERE p.id=?",
            )
            .bind(project)
            .fetch_optional(&self.0)
            .await?
        else {
            return Ok(audience);
        };
        if tenant != b && tenant != 0 {
            return Ok(audience);
        }
        let everyone = tenant == b || stamp == b;
        let members = sqlx::query_scalar::<_, i64>(
            "SELECT user_id FROM flow_project_members WHERE project_id=? UNION SELECT user_id FROM flow_workspace_members WHERE workspace_id=?",
        )
        .bind(project)
        .bind(workspace)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .collect::<HashSet<_>>();
        let follow_up = system.as_deref() == Some(onion_follow_ups::PROJECT_KEY);
        let mut others = BTreeSet::new();
        for &user in users {
            let owns = user == owner || user == creator;
            if owns
                || (everyone && (members.contains(&user) || (follow_up && assignee == Some(user))))
            {
                audience.readers.insert(user);
            } else if everyone && !personal {
                others.insert(user);
            }
        }
        if others.is_empty() {
            return Ok(audience);
        }
        let managers = sqlx::query_scalar::<_, i64>(
            "WITH people AS (
                SELECT user_id FROM flow_project_members WHERE project_id=? UNION SELECT user_id FROM flow_workspace_members WHERE workspace_id=?
                UNION SELECT ? UNION SELECT ?
            ), staffed AS (
                SELECT s.user_id,s.manager_staff_id,d.manager_staff_id department_manager_id FROM people p
                JOIN hr_staff s ON s.business_id=? AND s.user_id=p.user_id AND s.status<>'terminated'
                LEFT JOIN hr_departments d ON d.id=s.department_id AND d.business_id=s.business_id
            )
            SELECT m.user_id FROM (SELECT user_id,manager_staff_id manager_id FROM staffed UNION SELECT user_id,department_manager_id FROM staffed) r
            JOIN hr_staff m ON m.id=r.manager_id AND m.business_id=? WHERE m.user_id<>r.user_id",
        )
        .bind(project)
        .bind(workspace)
        .bind(owner)
        .bind(creator)
        .bind(b)
        .bind(b)
        .fetch_all(&self.0)
        .await?;
        for user in managers {
            if others.remove(&user) {
                audience.readers.insert(user);
            }
        }
        if tenant == b {
            audience.team_only = others;
        }
        Ok(audience)
    }
    async fn workspace_people(
        &self,
        workspace: i64,
        owner: Option<i64>,
    ) -> sqlx::Result<HashSet<i64>> {
        // Without a workspace row nobody is a member, whatever rows are left behind.
        let Some(owner) = owner else {
            return Ok(HashSet::new());
        };
        let mut people = sqlx::query_scalar::<_, i64>(
            "SELECT user_id FROM flow_workspace_members WHERE workspace_id=?",
        )
        .bind(workspace)
        .fetch_all(&self.0)
        .await?
        .into_iter()
        .collect::<HashSet<_>>();
        people.insert(owner);
        Ok(people)
    }
    /// Narrows `users`, all of them active, to those who might hold `flow:team:manage`. The flag is
    /// set for the owner and admins with an active membership, who always do; Identity still decides for anyone who is only
    /// assigned a role that grants or inherits it.
    pub async fn possible_team_managers(
        &self,
        b: i64,
        users: &BTreeSet<i64>,
    ) -> sqlx::Result<Vec<(i64, bool)>> {
        if users.is_empty() {
            return Ok(vec![]);
        }
        // The joins are in this order because MySQL otherwise reads every assignment in the
        // business once for each person.
        sqlx::query_as(
            "WITH RECURSIVE granting AS (
                SELECT r.id FROM authorization_role_permissions rp JOIN authorization_roles r ON r.id=rp.role_id
                WHERE rp.permission_key='flow:team:manage' AND r.business_id IN (0,?)
                UNION SELECT r.id FROM authorization_roles r JOIN granting g ON r.parent_role_id=g.id
            )
            SELECT * FROM (SELECT j.uid,(EXISTS(SELECT 1 FROM businesses b WHERE b.id=? AND b.owner_id=j.uid)
                OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=? AND m.user_id=j.uid AND m.member_type='admin' AND m.status='active')) always
                FROM JSON_TABLE(?,'$[*]' COLUMNS(uid BIGINT PATH '$')) j) u
            WHERE u.always OR EXISTS(SELECT 1 FROM authorization_role_assignments a STRAIGHT_JOIN granting r ON r.id=a.role_id
                WHERE a.business_id=? AND a.user_id=u.uid AND a.app_id='flow' AND a.status='active')
            OR EXISTS(SELECT 1 FROM user_group_members g
                STRAIGHT_JOIN authorization_role_assignments a ON a.business_id=g.business_id AND a.group_id=g.group_id AND a.app_id='flow' AND a.status='active'
                STRAIGHT_JOIN granting r ON r.id=a.role_id
                WHERE g.business_id=? AND g.user_id=u.uid)",
        )
        .bind(b)
        .bind(b)
        .bind(b)
        .bind(Json(users))
        .bind(b)
        .bind(b)
        .fetch_all(&self.0)
        .await
    }
    pub async fn presence(
        &self,
        b: i64,
        user: i64,
        date: &str,
    ) -> sqlx::Result<Option<GetPresenceResponse>> {
        let hr = SqlxLeaveRepository::new(self.0.clone());
        let Ok(employee) = hr.get_employee_id_by_user_id(b, user).await else {
            return Ok(None);
        };
        if employee <= 0
            || !hr
                .has_permission(b, employee, "view_directory")
                .await
                .unwrap_or(false)
        {
            return Ok(None);
        }
        let rows=sqlx::query_as::<_,(i64,i64,String,String,String)>("SELECT e.id,COALESCE(e.user_id,0),e.first_name,e.last_name,COALESCE(NULLIF(d.work_mode,''),'not_started')
            FROM (SELECT id,business_id,user_id,first_name,last_name,status,CAST(created_at AS DATETIME) AS created_at FROM hr_employees WHERE business_id=? ORDER BY created_at DESC LIMIT 5000) e
            LEFT JOIN flow_work_days d ON d.business_id=e.business_id AND d.employee_id=e.id AND d.date=?
            WHERE e.status IN ('active','probation') ORDER BY e.created_at DESC").bind(b).bind(date).fetch_all(&self.0).await?;
        let leave = hr
            .list_leave_calendar(b, 0, date, date)
            .await
            .map_err(|_| sqlx::Error::Protocol("leave calendar unavailable".into()))?
            .into_iter()
            .filter(|r| r.status == "approved")
            .map(|r| r.employee_id)
            .collect::<std::collections::HashSet<_>>();
        let presence = rows
            .into_iter()
            .map(|(id, user, first, last, mode)| PresenceEntry {
                employee_id: id.to_string(),
                user_id: user.to_string(),
                first_name: Some(first),
                last_name: Some(last),
                status: if leave.contains(&id) {
                    "on_leave".into()
                } else {
                    mode
                },
            })
            .collect();
        Ok(Some(GetPresenceResponse {
            presence,
            date: date.into(),
        }))
    }
    pub async fn public_projects(&self, b: i64, user: i64) -> sqlx::Result<Vec<ProfileProject>> {
        let rows=sqlx::query_as::<_,(i64,String,String,String,String,String,i64,i64)>("SELECT p.id,p.name,COALESCE(p.icon,''),COALESCE(p.color,''),COALESCE(p.description,''),COALESCE(p.status,'active'),
            COUNT(IF(t.id IS NOT NULL AND COALESCE(s.bucket,t.status,'todo')<>'cancelled',1,NULL)),COUNT(IF(COALESCE(s.bucket,t.status)='done',1,NULL))
            FROM flow_projects p LEFT JOIN flow_tasks t ON t.project_id=p.id AND t.parent_task_id IS NULL AND COALESCE(t.archived,FALSE)=FALSE
            LEFT JOIN flow_statuses s ON s.id=t.status_id AND s.project_id=t.project_id
            WHERE p.business_id=? AND p.created_by=? AND p.visibility='public' AND p.is_personal=FALSE AND p.archived_at IS NULL
            GROUP BY p.id ORDER BY p.created_at DESC,p.id DESC LIMIT 24").bind(b).bind(user).fetch_all(&self.0).await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, icon, color, description, status, total, done)| ProfileProject {
                    id,
                    name,
                    icon,
                    color,
                    description,
                    status,
                    task_count: total as i32,
                    completed_count: done as i32,
                },
            )
            .collect())
    }
}

use super::IdentityService;
use onion_platform::backplane::realtime::Membership;
use sqlx::{MySqlPool, Row};
use std::sync::Arc;

pub struct Topics {
    pub pool: MySqlPool,
    pub identity: Arc<IdentityService>,
}
#[async_trait::async_trait]
impl Membership for Topics {
    async fn allowed(&self, user: i64, scope: &str, id: i64) -> bool {
        if user <= 0 || id <= 0 {
            return false;
        }
        match scope {
            "business" => self.identity.effective_access(id, user).await.is_ok(),
            "workspace" => self.workspace(user, id, 0).await.unwrap_or(false),
            "project" => self.project(user, id, 0).await.unwrap_or(false),
            "task" => self.task(user, id).await.unwrap_or(false),
            _ => false,
        }
    }
}
impl Topics {
    async fn workspace(&self, user: i64, id: i64, stamp: i64) -> sqlx::Result<bool> {
        let (owner,b,member)=sqlx::query_as::<_,(i64,i64,i64)>("SELECT w.owner_id,COALESCE(w.business_id,0),CAST(EXISTS(SELECT 1 FROM flow_workspace_members m WHERE m.workspace_id=w.id AND m.user_id=?) AS SIGNED) FROM flow_workspaces w WHERE w.id=?")
            .bind(user).bind(id).fetch_one(&self.pool).await?;
        if stamp != 0 && stamp != b {
            return Ok(false);
        }
        if b == 0 {
            return Ok(owner == user);
        }
        Ok((owner == user || member == 1) && self.identity.effective_access(b, user).await.is_ok())
    }
    async fn project(&self, user: i64, id: i64, stamp: i64) -> sqlx::Result<bool> {
        let row=sqlx::query("SELECT p.owner_id,p.created_by,p.is_personal,p.workspace_id,CAST(CASE WHEN p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id)
            THEN COALESCE(w.business_id,0) ELSE COALESCE(p.business_id,0) END AS SIGNED) business_id,
            CAST(EXISTS(SELECT 1 FROM flow_project_members m WHERE m.project_id=p.id AND m.user_id=?) OR
            EXISTS(SELECT 1 FROM flow_workspace_members wm WHERE wm.workspace_id=p.workspace_id AND wm.user_id=?) AS SIGNED) member_access
            FROM flow_projects p LEFT JOIN flow_workspaces w ON w.id=p.workspace_id WHERE p.id=?")
            .bind(user).bind(user).bind(id).fetch_one(&self.pool).await?;
        let b: i64 = row.try_get("business_id")?;
        let owner: i64 = row.try_get("owner_id")?;
        let creator = row
            .try_get::<Option<i64>, _>("created_by")?
            .unwrap_or_default();
        let owns = owner == user || creator == user;
        if b == 0 && stamp == 0 {
            return Ok(owns);
        }
        if stamp > 0 && b > 0 && stamp != b {
            return Ok(false);
        }
        let business = if b == 0 { stamp } else { b };
        let Ok(access) = self.identity.effective_access(business, user).await else {
            return Ok(false);
        };
        if owns || row.try_get::<i64, _>("member_access")? == 1 {
            return Ok(true);
        }
        if row.try_get::<bool, _>("is_personal")? {
            return Ok(false);
        }
        if b == business
            && (access.is_owner
                || access.is_admin
                || access.apps.iter().any(|app| {
                    app.app_id == "flow" && app.permissions.iter().any(|v| v == "flow:team:manage")
                }))
        {
            return Ok(true);
        }
        let workspace: Option<i64> = row.try_get("workspace_id")?;
        onion_flow_workspaces::infrastructure::manages_project(
            &self.pool, business, user, owner, creator, id, workspace,
        )
        .await
    }
    async fn task(&self, user: i64, id: i64) -> sqlx::Result<bool> {
        let (b, owner, project, workspace, follow_up) =
            sqlx::query_as::<_, (i64, i64, Option<i64>, Option<i64>, bool)>(
                "SELECT t.business_id,t.owner_id,t.project_id,t.workspace_id,COALESCE(t.assignee_id=? AND p.system_key=? AND p.business_id=t.business_id,FALSE)
                FROM flow_tasks t LEFT JOIN flow_projects p ON p.id=t.project_id WHERE t.id=?",
            )
            .bind(user)
            .bind(onion_follow_ups::PROJECT_KEY)
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        if follow_up {
            return Ok(self.identity.effective_access(b, user).await.is_ok());
        }
        if let Some(p) = project.filter(|p| *p > 0) {
            return self.project(user, p, b).await;
        }
        if let Some(w) = workspace.filter(|w| *w > 0) {
            return self.workspace(user, w, b).await;
        }
        Ok(owner == user && (b == 0 || self.identity.effective_access(b, user).await.is_ok()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use onion_identity::infrastructure::IdentityRepository;
    use std::time::Duration;

    #[tokio::test]
    #[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
    async fn a_follow_up_streams_to_its_assignee_only() {
        let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
        let pool = MySqlPool::connect(&url).await.unwrap();
        // 885301 owns business 8853. 885302 and 885303 work there, 885304 only in 8854.
        sqlx::raw_sql("DELETE FROM authorization_business_members WHERE business_id IN (8853,8854);
            DELETE FROM user_provisioning_states WHERE user_id BETWEEN 885301 AND 885304;
            DELETE FROM users WHERE id BETWEEN 885301 AND 885304;
            DELETE FROM businesses WHERE id IN (8853,8854);
            DELETE FROM flow_tasks WHERE business_id=8853;
            DELETE FROM flow_projects WHERE business_id=8853;
            INSERT INTO businesses(id,name,owner_id) VALUES(8853,'Topic 8853',885301),(8854,'Topic 8854',885304);
            INSERT INTO users(id,email,full_name,password_hash) VALUES(885301,'1@topic.test','O','x'),(885302,'2@topic.test','A','x'),(885303,'3@topic.test','B','x'),(885304,'4@topic.test','C','x');
            INSERT INTO user_provisioning_states(user_id,business_id,mode,state) VALUES(885301,8853,'invitation','active'),(885302,8853,'invitation','active'),(885303,8853,'invitation','active'),(885304,8854,'invitation','active');
            INSERT INTO authorization_business_members(business_id,user_id,member_type,status) VALUES(8853,885302,'member','active'),(8853,885303,'member','active');
            INSERT INTO flow_projects(id,workspace_id,owner_id,business_id,name,created_by,system_key) VALUES(885301,0,885301,8853,'CRM follow-ups',885301,'crm_follow_ups'),(885302,0,885301,8853,'Board',885301,NULL);
            INSERT INTO flow_tasks(id,project_id,workspace_id,owner_id,business_id,title,assignee_id,reporter_id) VALUES(885301,885301,0,885301,8853,'Call',885302,885301),
                (885302,885301,0,885301,8853,'Forged',885304,885301),(885303,885302,0,885301,8853,'Board task',885302,885301);")
            .execute(&pool)
            .await
            .unwrap();
        let topics = Topics {
            identity: Arc::new(IdentityService::new(
                IdentityRepository::new(pool.clone()),
                String::new(),
                Duration::ZERO,
            )),
            pool,
        };
        for (user, task, allowed) in [
            (885301, 885301, true),
            (885302, 885301, true),
            (885303, 885301, false),
            (885304, 885301, false),
            (885304, 885302, false),
            (885302, 885303, false),
        ] {
            assert_eq!(
                topics.allowed(user, "task", task).await,
                allowed,
                "{user} on {task}"
            );
        }
        assert!(!topics.allowed(885302, "project", 885301).await);
    }
}

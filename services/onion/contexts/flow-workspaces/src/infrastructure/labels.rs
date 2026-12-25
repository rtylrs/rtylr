use super::{Page, Store};
use voxie_contracts::contracts::flow::label::v1::types::Label;
impl Store {
    pub(super) async fn valid_labels(
        db: &mut sqlx::MySqlConnection,
        b: i64,
        added: &std::collections::BTreeSet<i64>,
    ) -> sqlx::Result<bool> {
        if added.is_empty() {
            return Ok(true);
        }
        let mut q=sqlx::QueryBuilder::new("SELECT COUNT(*) FROM flow_labels l LEFT JOIN flow_workspaces w ON w.id=l.workspace_id WHERE l.id IN (");
        let mut list = q.separated(",");
        for v in added {
            list.push_bind(*v);
        }
        q.push(") AND (l.business_id=")
            .push_bind(b)
            .push(" OR (l.business_id=0 AND w.business_id=")
            .push_bind(b)
            .push("))");
        Ok(q.build_query_scalar::<i64>().fetch_one(db).await? == added.len() as i64)
    }
    pub async fn set_labels(
        &self,
        b: i64,
        user: i64,
        id: i64,
        admin: bool,
        ids: &[i64],
    ) -> sqlx::Result<crate::domain::LabelChange> {
        use crate::domain::LabelChange::*;
        use sqlx::{types::Json, Row};
        let mut tx = self.0.begin().await?;
        let Some(row) = Self::lock_editable_task(&mut tx, b, user, id, admin).await? else {
            return Ok(Denied);
        };
        let owns = row.try_get::<Option<i64>, _>(7)? == Some(user)
            || row.try_get::<Option<i64>, _>(8)? == Some(user);
        let member: Option<&str> = row.try_get(12)?;
        let workspace_owner = row.try_get::<Option<i64>, _>(14)? == Some(user);
        let current = row
            .try_get::<Option<Json<Vec<i64>>>, _>(5)?
            .map(|v| v.0)
            .unwrap_or_default();
        if current == ids {
            return Ok(Unchanged);
        }
        let added = ids
            .iter()
            .filter(|v| !current.contains(v))
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if !Self::valid_labels(&mut tx, b, &added).await? {
            return Ok(Unknown);
        }
        let follow_up: bool = row.try_get(17)?;
        if !owns
            && !follow_up
            && member.is_none()
            && !workspace_owner
            && row.try_get::<Option<i64>, _>(16)?.is_none()
        {
            return Ok(Refused);
        }
        sqlx::query("UPDATE flow_tasks SET labels=? WHERE id=? AND business_id IN (0,?)")
            .bind(Json(ids))
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Updated(row.try_get(4)?))
    }
    pub(super) async fn lock_editable_task(
        tx: &mut sqlx::MySqlConnection,
        b: i64,
        user: i64,
        id: i64,
        admin: bool,
    ) -> sqlx::Result<Option<sqlx::mysql::MySqlRow>> {
        use sqlx::Row;
        let Some(row)=sqlx::query("SELECT t.project_id,t.workspace_id,t.owner_id,t.business_id,t.assignee_id,t.labels,
            COALESCE(tw.business_id,0),p.owner_id,p.created_by,IF(p.business_id=0 OR (p.is_personal AND p.business_id=p.owner_id),COALESCE(w.business_id,0),p.business_id),
            p.is_personal,p.workspace_id,pm.role,wm.role,tw.owner_id,w.owner_id,tm.user_id,COALESCE(t.assignee_id=? AND p.system_key=?,FALSE)
            FROM flow_tasks t LEFT JOIN flow_workspaces tw ON tw.id=t.workspace_id
            LEFT JOIN flow_projects p ON p.id=t.project_id LEFT JOIN flow_workspaces w ON w.id=p.workspace_id
            LEFT JOIN flow_project_members pm ON pm.project_id=p.id AND pm.user_id=?
            LEFT JOIN flow_workspace_members wm ON wm.workspace_id=IF(t.project_id=0,t.workspace_id,p.workspace_id) AND wm.user_id=?
            LEFT JOIN flow_workspace_members tm ON tm.workspace_id=t.workspace_id AND tm.user_id=?
            WHERE t.id=? AND t.business_id IN (0,?) FOR UPDATE").bind(user).bind(onion_follow_ups::PROJECT_KEY).bind(user).bind(user).bind(user).bind(id).bind(b).fetch_optional(&mut *tx).await? else{return Ok(None)};
        let project: i64 = row.try_get(0)?;
        let workspace: i64 = row.try_get(1)?;
        let owner: i64 = row.try_get(2)?;
        let stamp: i64 = row.try_get(3)?;
        let po: Option<i64> = row.try_get(7)?;
        let creator: Option<i64> = row.try_get(8)?;
        let owns = po == Some(user) || creator == Some(user);
        let member: Option<&str> = row.try_get(12)?;
        let roster: Option<&str> = row.try_get(13)?;
        let workspace_owner = row.try_get::<Option<i64>, _>(14)? == Some(user);
        let writes = |role: Option<&str>| matches!(role, Some("admin" | "manager" | "member"));
        let allowed = if project > 0 {
            let Some(tenant) = row.try_get::<Option<i64>, _>(9)? else {
                return Ok(None);
            };
            if tenant != b && !(tenant == 0 && (stamp == b || owns)) {
                return Ok(None);
            }
            if admin || po == Some(user) || row.try_get::<bool, _>(17)? {
                true
            } else if member.is_some() {
                writes(member)
            } else {
                row.try_get::<Option<i64>, _>(15)? == Some(user)
                    || writes(roster)
                    || (!row.try_get::<bool, _>(10)?
                        && super::manages_project(
                            &mut *tx,
                            b,
                            user,
                            po.unwrap_or_default(),
                            creator.unwrap_or_default(),
                            project,
                            row.try_get(11)?,
                        )
                        .await
                        .unwrap_or(false))
            }
        } else {
            let tenant = if stamp == 0 { row.try_get(6)? } else { stamp };
            if tenant != b && !(tenant == 0 && owner == user) {
                return Ok(None);
            }
            admin
                || if workspace > 0 {
                    workspace_owner || writes(roster)
                } else {
                    owner == user
                }
        };
        Ok(allowed.then_some(row))
    }
    pub async fn personal(&self, b: i64, user: i64) -> sqlx::Result<i64> {
        let mut tx = self.0.begin().await?;
        if let Some(id)=sqlx::query_scalar("SELECT id FROM flow_workspaces WHERE owner_id=? AND business_id=? AND (is_personal OR is_default) ORDER BY is_personal DESC,is_default DESC,id LIMIT 1").bind(user).bind(b).fetch_optional(&mut *tx).await?{
            return Ok(id)
        }
        let id=sqlx::query("INSERT INTO flow_workspaces(owner_id,business_id,name,icon,color,is_default,is_personal,created_by) VALUES(?,?,'Personal','🏠','#64C5B9',TRUE,TRUE,?)").bind(user).bind(b).bind(user).execute(&mut *tx).await?.last_insert_id() as i64;
        sqlx::query(
            "INSERT INTO flow_workspace_members(workspace_id,user_id,role) VALUES(?,?,'admin')",
        )
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }
    pub async fn workspace_role(&self, b: i64, user: i64, id: i64) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar("SELECT IF(w.owner_id=?,'admin',COALESCE(m.role,'viewer')) FROM flow_workspaces w
            LEFT JOIN flow_workspace_members m ON m.workspace_id=w.id AND m.user_id=?
            WHERE w.id=? AND (w.business_id=? OR (w.business_id=0 AND w.owner_id=?)) AND (w.owner_id=? OR m.user_id IS NOT NULL)")
            .bind(user).bind(user).bind(id).bind(b).bind(user).bind(user).fetch_optional(&self.0).await
    }
    pub async fn labels(
        &self,
        b: i64,
        workspace: Option<i64>,
        p: &Page,
    ) -> sqlx::Result<(Vec<Label>, i64)> {
        let (field, id) = match workspace {
            Some(w) => ("workspace_id", w),
            None => ("business_id", b),
        };
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM flow_labels WHERE {field}=?"
        )))
        .bind(id)
        .fetch_one(&self.0)
        .await?;
        let rows=sqlx::query_as::<_,(i64,i64,String,String,String)>(sqlx::AssertSqlSafe(format!("SELECT id,workspace_id,name,color,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM flow_labels WHERE {field}=? ORDER BY name LIMIT ? OFFSET ?")))
            .bind(id).bind(p.limit).bind(p.offset().min(i32::MAX.into())).fetch_all(&self.0).await?;
        Ok((
            rows.into_iter()
                .map(|(id, workspace_id, name, color, created_at)| Label {
                    id,
                    workspace_id,
                    name,
                    color,
                    created_at,
                })
                .collect(),
            total,
        ))
    }
    pub async fn create_label(
        &self,
        b: i64,
        workspace_id: i64,
        name: String,
        color: String,
    ) -> sqlx::Result<Label> {
        let id = sqlx::query(
            "INSERT INTO flow_labels(workspace_id,business_id,name,color) VALUES(?,?,?,?)",
        )
        .bind(workspace_id)
        .bind(b)
        .bind(&name)
        .bind(&color)
        .execute(&self.0)
        .await?
        .last_insert_id() as i64;
        let created_at = if workspace_id == 0 {
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
        } else {
            "0001-01-01T00:00:00Z".into()
        };
        Ok(Label {
            id,
            workspace_id,
            name,
            color,
            created_at,
        })
    }
    pub async fn label_workspace(&self, b: i64, id: i64) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar("SELECT w.id FROM flow_labels l JOIN flow_workspaces w ON w.id=l.workspace_id WHERE l.id=? AND w.business_id=?").bind(id).bind(b).fetch_optional(&self.0).await
    }
    pub async fn mutate_label(
        &self,
        b: i64,
        user: i64,
        id: i64,
        fields: Option<(String, String)>,
    ) -> sqlx::Result<bool> {
        let mut q = sqlx::QueryBuilder::new("");
        if let Some((name, color)) = fields {
            q.push("UPDATE flow_labels SET name=")
                .push_bind(name.clone())
                .push(",color=")
                .push_bind(color.clone())
                .push(" WHERE (BINARY name<>BINARY ")
                .push_bind(name)
                .push(" OR BINARY color<>BINARY ")
                .push_bind(color)
                .push(") AND ");
        } else {
            q.push("DELETE FROM flow_labels WHERE ");
        }
        q.push("id=").push_bind(id).push(" AND ((business_id<>0 AND business_id=").push_bind(b)
            .push(") OR EXISTS(SELECT 1 FROM flow_workspaces w WHERE w.id=flow_labels.workspace_id AND w.owner_id=").push_bind(user)
            .push(") OR EXISTS(SELECT 1 FROM flow_workspace_members m WHERE m.workspace_id=flow_labels.workspace_id AND m.user_id=").push_bind(user).push("))");
        Ok(q.build().execute(&self.0).await?.rows_affected() > 0)
    }
}

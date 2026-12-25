use super::Store;
use crate::{
    domain::{
        statuses::{self, Error},
        Caller,
    },
    status::{Status, StatusTemplateItem as Item},
};
use onion_platform::database::begin_read_committed;
use sqlx::{types::Json, MySqlConnection, QueryBuilder, Row};
mod columns;
mod transitions;
const BATCH: usize = 500;
async fn template(db: &mut MySqlConnection, b: i64) -> sqlx::Result<Vec<Item>> {
    let rows=sqlx::query("SELECT name,bucket,legacy_status,color,sort_order FROM flow_status_templates WHERE business_id=? ORDER BY sort_order,id").bind(b).try_map(|r:sqlx::mysql::MySqlRow|Ok(Item{name:r.try_get(0)?,bucket:r.try_get(1)?,legacy_status:r.try_get(2)?,color:r.try_get(3)?,sort_order:r.try_get(4)?})).fetch_all(db).await?;
    Ok(if rows.is_empty() {
        statuses::defaults()
    } else {
        rows
    })
}
async fn project_admin(db: &mut MySqlConnection, c: Caller, p: i64) -> Result<(), Error> {
    let row=sqlx::query("SELECT 1 FROM flow_projects p LEFT JOIN flow_project_members m ON m.project_id=p.id AND m.user_id=?
        LEFT JOIN flow_workspaces w ON w.id=p.workspace_id LEFT JOIN flow_workspace_members wm ON wm.workspace_id=w.id AND wm.user_id=?
        WHERE p.id=? AND p.business_id=? AND (? OR p.owner_id=? OR m.role='admin' OR (m.role IS NULL AND (wm.role='admin' OR w.owner_id=?))) FOR UPDATE")
        .bind(c.user).bind(c.user).bind(p).bind(c.business).bind(c.admin).bind(c.user).bind(c.user).fetch_optional(db).await?;
    row.map(|_| ()).ok_or(Error::Denied)
}
async fn list(db: &mut MySqlConnection, b: i64, p: i64) -> sqlx::Result<Vec<Status>> {
    read_statuses(db, b, p, true).await
}
async fn read_statuses(
    db: &mut MySqlConnection,
    b: i64,
    p: i64,
    lock: bool,
) -> sqlx::Result<Vec<Status>> {
    let suffix = if lock { "FOR UPDATE" } else { "" };
    sqlx::query(&format!("SELECT id,project_id,name,bucket,legacy_status,color,sort_order,is_default,COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'') FROM flow_statuses WHERE business_id=? AND project_id=? ORDER BY sort_order,id {suffix}"))
        .bind(b).bind(p).try_map(|r:sqlx::mysql::MySqlRow|Ok(Status{id:r.try_get(0)?,project_id:r.try_get(1)?,name:r.try_get(2)?,bucket:r.try_get(3)?,legacy_status:r.try_get(4)?,color:r.try_get(5)?,sort_order:r.try_get(6)?,is_default:r.try_get(7)?,created_at:r.try_get(8)?})).fetch_all(db).await
}
impl Store {
    pub async fn status_template(&self, b: i64) -> Result<Vec<Item>, Error> {
        let mut conn = self.0.acquire().await?;
        Ok(template(&mut conn, b).await?)
    }
    pub async fn replace_template(&self, b: i64, items: &[Item]) -> Result<(), Error> {
        let mut tx = self.0.begin().await?;
        sqlx::query("DELETE FROM flow_status_templates WHERE business_id=?")
            .bind(b)
            .execute(&mut *tx)
            .await?;
        for items in items.chunks(BATCH) {
            QueryBuilder::new("INSERT INTO flow_status_templates(business_id,name,bucket,legacy_status,color,sort_order) ")
                .push_values(items, |mut row, i| {
                    row.push_bind(b)
                        .push_bind(&i.name)
                        .push_bind(&i.bucket)
                        .push_bind(&i.legacy_status)
                        .push_bind(&i.color)
                        .push_bind(i.sort_order);
                })
                .build()
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
    pub async fn statuses(&self, c: Caller, p: i64) -> Result<Vec<Status>, Error> {
        let mut tx = self.0.begin().await?;
        // Serialize seeders before the first snapshot read, without locking empty status ranges across projects.
        let b = c.business;
        sqlx::query("SELECT id FROM flow_projects WHERE business_id=? AND id=? FOR UPDATE")
            .bind(b)
            .bind(p)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Denied)?;
        if !super::days::readable(&mut tx, c, p, None)
            .await
            .unwrap_or(false)
            && !onion_follow_ups::assigned_in(&mut tx, b, p, c.user).await?
        {
            return Err(Error::Denied);
        }
        let mut rows = read_statuses(&mut tx, b, p, false).await?;
        if rows.is_empty() {
            let items = template(&mut tx, b).await?;
            let mut assigned = false;
            for items in items.chunks(BATCH) {
                QueryBuilder::new("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,is_default,created_by) ")
                    .push_values(items, |mut row, i| {
                        let default = !assigned && i.legacy_status == "todo";
                        assigned |= default;
                        row.push_bind(b)
                            .push_bind(p)
                            .push_bind(&i.name)
                            .push_bind(&i.bucket)
                            .push_bind(&i.legacy_status)
                            .push_bind(&i.color)
                            .push_bind(i.sort_order)
                            .push_bind(default)
                            .push_bind(c.user);
                    })
                    .build()
                    .execute(&mut *tx)
                    .await?;
            }
            rows = read_statuses(&mut tx, b, p, false).await?;
        }
        tx.commit().await?;
        Ok(rows)
    }
    pub async fn save_status(
        &self,
        c: Caller,
        mut p: i64,
        id: Option<i64>,
        mut item: Item,
        default: bool,
    ) -> Result<Status, Error> {
        let b = c.business;
        let mut tx = begin_read_committed(&self.0).await?;
        if let Some(id) = id {
            p = sqlx::query_scalar(
                "SELECT project_id FROM flow_statuses WHERE business_id=? AND id=?",
            )
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::Missing)?;
        }
        project_admin(&mut tx, c, p).await?;
        statuses::normalize(&mut item)?;
        let rows = list(&mut tx, b, p).await?;
        if default {
            sqlx::query("UPDATE flow_statuses SET is_default=FALSE WHERE business_id=? AND project_id=? AND is_default").bind(b).bind(p).execute(&mut *tx).await?;
        }
        let id = if let Some(id) = id {
            let old = rows.iter().find(|s| s.id == id).ok_or(Error::Missing)?;
            let moved = old.bucket != item.bucket;
            if !default
                && !old.is_default
                && old.name == item.name
                && old.bucket == item.bucket
                && old.legacy_status == item.legacy_status
                && old.color == item.color
                && old.sort_order == item.sort_order
            {
                return Err(Error::Missing);
            }
            sqlx::query("UPDATE flow_statuses SET name=?,bucket=?,legacy_status=?,color=?,sort_order=?,is_default=? WHERE id=? AND business_id=? AND project_id=?")
                .bind(item.name).bind(item.bucket).bind(item.legacy_status).bind(item.color).bind(item.sort_order).bind(default).bind(id).bind(b).bind(p).execute(&mut *tx).await?;
            if moved {
                let linked = onion_follow_ups::tasks_in_status(&mut tx, b, id).await?;
                onion_follow_ups::tasks_changed(&mut tx, b, c.user, &linked).await?;
            }
            id
        } else {
            if item.sort_order == 0 {
                item.sort_order = rows.last().map_or(0, |s| s.sort_order.wrapping_add(1))
            }
            sqlx::query("INSERT INTO flow_statuses(business_id,project_id,name,bucket,legacy_status,color,sort_order,is_default,created_by) VALUES(?,?,?,?,?,?,?,?,?)")
                .bind(b).bind(p).bind(item.name).bind(item.bucket).bind(item.legacy_status).bind(item.color).bind(item.sort_order).bind(default).bind(c.user).execute(&mut *tx).await?.last_insert_id() as i64
        };
        let saved = list(&mut tx, b, p)
            .await?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or(Error::Missing)?;
        tx.commit().await?;
        Ok(saved)
    }
    pub async fn reorder(&self, c: Caller, p: i64, ids: &[i64]) -> Result<Vec<Status>, Error> {
        let mut tx = begin_read_committed(&self.0).await?;
        project_admin(&mut tx, c, p).await?;
        let mut current = list(&mut tx, c.business, p)
            .await?
            .into_iter()
            .map(|s| s.id)
            .collect::<std::collections::HashSet<_>>();
        if current.len() != ids.len() || ids.iter().any(|id| !current.remove(id)) {
            return Err(Error::Invalid("The new order must list every status in this project exactly once. Reload the board and try again."));
        }
        sqlx::query("UPDATE flow_statuses s JOIN JSON_TABLE(?,'$[*]' COLUMNS(pos FOR ORDINALITY,sid BIGINT PATH '$')) j ON j.sid=s.id SET s.sort_order=(j.pos-1)*10 WHERE s.business_id=? AND s.project_id=?")
            .bind(Json(ids)).bind(c.business).bind(p).execute(&mut *tx).await?;
        let rows = list(&mut tx, c.business, p).await?;
        tx.commit().await?;
        Ok(rows)
    }
}

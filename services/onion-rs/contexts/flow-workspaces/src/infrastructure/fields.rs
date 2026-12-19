use super::Store;
use crate::domain::{
    fields::{Error, Field},
    Caller,
};
use serde_json::{json, Value};
use sqlx::{types::Json, MySqlConnection, Row};
use std::collections::HashMap;
use voxie_contracts::contracts::flow::task::v2::types::{TaskFieldValue, TaskFieldValueInput};

async fn load(
    db: &mut MySqlConnection,
    b: i64,
    p: Option<i64>,
    id: Option<i64>,
    counts: bool,
) -> sqlx::Result<Vec<Field>> {
    sqlx::query("SELECT f.id,f.project_id,f.name,f.type,f.options,f.required,f.default_value,f.sort_order,
        DATE_FORMAT(f.created_at,'%Y-%m-%dT%H:%i:%sZ'),DATE_FORMAT(f.updated_at,'%Y-%m-%dT%H:%i:%sZ'),
        (SELECT COUNT(*) FROM flow_task_field_values v WHERE ? AND v.business_id=f.business_id AND v.field_id=f.id)
        FROM flow_custom_fields f WHERE f.business_id=? AND (? IS NULL OR f.project_id=?) AND (? IS NULL OR f.id=?) ORDER BY f.sort_order,f.id")
    .bind(counts).bind(b).bind(p).bind(p).bind(id).bind(id)
    .try_map(|r:sqlx::mysql::MySqlRow|{
        let default=r.try_get::<Option<Json<Value>>,_>(6)?.map(|j|j.0).unwrap_or_default();
        Ok(Field{id:r.try_get(0)?,project_id:r.try_get(1)?,name:r.try_get(2)?,r#type:r.try_get(3)?,
            options:r.try_get::<Option<Json<Vec<_>>>,_>(4)?.map(|j|j.0).unwrap_or_default(),required:r.try_get(5)?,
            default_value:default["value"].as_str().unwrap_or_default().into(),
            default_values:default["values"].as_array().into_iter().flatten().filter_map(|v|v.as_str().map(String::from)).collect(),
            sort_order:r.try_get(7)?,created_at:r.try_get(8)?,updated_at:r.try_get(9)?,value_count:r.try_get::<i64,_>(10)? as i32})
    }).fetch_all(db).await
}
impl Store {
    pub async fn write_values(
        &self,
        b: i64,
        p: i64,
        id: i64,
        writes: Vec<(&Field, TaskFieldValueInput)>,
    ) -> Result<HashMap<String, TaskFieldValue>, Error> {
        let mut tx = self.0.begin().await?;
        sqlx::query(
            "SELECT id FROM flow_tasks WHERE business_id=? AND project_id=? AND id=? FOR UPDATE",
        )
        .bind(b)
        .bind(p)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::Denied)?;
        Self::persist_values(&mut tx, b, p, id, writes).await?;
        let mut values = Self::read_values(&mut tx, b, &[id]).await?;
        tx.commit().await?;
        Ok(values.remove(&id).unwrap_or_default())
    }
    pub(super) async fn persist_values(
        tx: &mut MySqlConnection,
        b: i64,
        p: i64,
        id: i64,
        writes: Vec<(&Field, TaskFieldValueInput)>,
    ) -> Result<(), Error> {
        for (f, input) in writes {
            sqlx::query("SELECT id FROM flow_custom_fields WHERE business_id=? AND project_id=? AND id=? FOR SHARE").bind(b).bind(p).bind(f.id).fetch_optional(&mut *tx).await?.ok_or(Error::Missing)?;
            if input.value.is_empty() && input.values.is_empty() {
                sqlx::query("DELETE FROM flow_task_field_values WHERE business_id=? AND task_id=? AND field_id=?").bind(b).bind(id).bind(f.id).execute(&mut *tx).await?;
                continue;
            }
            let (mut text, mut number, mut date, mut json) = (None, None, None, None);
            match f.r#type.as_str() {
                "number" => number = Some(input.value.as_str()),
                "checkbox" => number = Some(if input.value == "true" { "1" } else { "0" }),
                "date" => date = Some(input.value.as_str()),
                "multi_select" | "person" => json = Some(Json(input.values)),
                _ => text = Some(input.value.as_str()),
            }
            sqlx::query("INSERT INTO flow_task_field_values(business_id,task_id,field_id,value_text,value_number,value_date,value_json) VALUES(?,?,?,?,?,?,?)
               ON DUPLICATE KEY UPDATE value_text=VALUES(value_text),value_number=VALUES(value_number),value_date=VALUES(value_date),value_json=VALUES(value_json)")
                .bind(b).bind(id).bind(f.id).bind(text).bind(number).bind(date).bind(json).execute(&mut *tx).await?;
        }
        Ok(())
    }
    pub(super) async fn read_values(
        db: &mut MySqlConnection,
        b: i64,
        ids: &[i64],
    ) -> sqlx::Result<HashMap<i64, HashMap<String, TaskFieldValue>>> {
        let rows=sqlx::query("SELECT v.field_id,COALESCE(CASE f.type WHEN 'checkbox' THEN IF(v.value_number=1,'true','false')
            WHEN 'number' THEN TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM CAST(v.value_number AS CHAR)))
            WHEN 'date' THEN DATE_FORMAT(v.value_date,'%Y-%m-%d') ELSE v.value_text END,''),v.value_json,v.task_id
            FROM flow_task_field_values v JOIN flow_custom_fields f ON f.id=v.field_id AND f.business_id=v.business_id
            JOIN flow_tasks t ON t.id=v.task_id AND t.business_id=v.business_id AND t.project_id=f.project_id
            JOIN JSON_TABLE(?,'$[*]' COLUMNS(tid BIGINT PATH '$')) j ON j.tid=v.task_id
            WHERE v.business_id=?").bind(Json(ids)).bind(b).fetch_all(db).await?;
        let mut values = HashMap::new();
        for row in rows {
            values
                .entry(row.try_get::<i64, _>(3)?)
                .or_insert_with(HashMap::new)
                .insert(
                    row.try_get::<i64, _>(0)?.to_string(),
                    TaskFieldValue {
                        value: row.try_get(1)?,
                        values: row
                            .try_get::<Option<Json<Vec<String>>>, _>(2)?
                            .map(|v| v.0)
                            .unwrap_or_default(),
                    },
                );
        }
        Ok(values)
    }
    pub async fn sees_project(&self, c: Caller, p: i64) -> bool {
        let Ok(mut db) = self.0.acquire().await else {
            return false;
        };
        super::days::readable(&mut db, c, p, None)
            .await
            .unwrap_or(false)
    }
    pub async fn fields(&self, c: Caller, p: i64) -> Result<Vec<Field>, Error> {
        if !self.sees_project(c, p).await {
            return Err(Error::Denied);
        }
        let mut db = self.0.acquire().await?;
        Ok(load(&mut db, c.business, Some(p), None, true).await?)
    }
    pub async fn field(&self, b: i64, id: i64) -> Result<Field, Error> {
        let mut db = self.0.acquire().await?;
        load(&mut db, b, None, Some(id), false)
            .await?
            .pop()
            .ok_or(Error::Missing)
    }
    pub async fn save_field(
        &self,
        c: Caller,
        f: &Field,
        removed: &[String],
    ) -> Result<Field, Error> {
        let b = c.business;
        let p = f.project_id;
        let mut tx = self.0.begin().await?;
        let options = (!f.options.is_empty()).then_some(Json(&f.options));
        let default = if !f.default_values.is_empty() {
            Some(Json(json!({"values":f.default_values})))
        } else if !f.default_value.is_empty() {
            Some(Json(json!({"value":f.default_value})))
        } else {
            None
        };
        let id = if f.id == 0 {
            sqlx::query("SELECT id FROM flow_projects WHERE id=? AND business_id=? FOR UPDATE")
                .bind(p)
                .bind(b)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(Error::Denied)?;
            let (count,last)=sqlx::query_as::<_,(i64,Option<i32>)>("SELECT COUNT(*),MAX(sort_order) FROM flow_custom_fields WHERE project_id=? AND business_id=?").bind(p).bind(b).fetch_one(&mut *tx).await?;
            if count >= 50 {
                return Err(Error::Conflict(
                    "A project can have at most 50 custom fields",
                ));
            }
            sqlx::query("INSERT INTO flow_custom_fields(business_id,project_id,name,type,options,required,default_value,sort_order,created_by) VALUES(?,?,?,?,?,?,?,?,?)")
                .bind(b).bind(p).bind(&f.name).bind(&f.r#type).bind(options).bind(f.required).bind(default).bind(last.map_or(0,|n|i64::from(n)+10)).bind(c.user).execute(&mut *tx).await?.last_insert_id() as i64
        } else {
            if sqlx::query("UPDATE flow_custom_fields SET name=?,options=?,required=?,default_value=? WHERE id=? AND business_id=? AND project_id=?")
                .bind(&f.name).bind(options).bind(f.required).bind(default).bind(f.id).bind(b).bind(p).execute(&mut *tx).await?.rows_affected()==0{return Err(Error::Missing)}
            for option in removed {
                if f.r#type == "select" {
                    sqlx::query("DELETE FROM flow_task_field_values WHERE field_id=? AND business_id=? AND value_text=?").bind(f.id).bind(b).bind(option).execute(&mut *tx).await?;
                } else {
                    sqlx::query("UPDATE flow_task_field_values SET value_json=JSON_REMOVE(value_json,JSON_UNQUOTE(JSON_SEARCH(value_json,'one',?))) WHERE field_id=? AND business_id=? AND JSON_SEARCH(value_json,'one',?) IS NOT NULL")
                    .bind(option).bind(f.id).bind(b).bind(option).execute(&mut *tx).await?;
                }
            }
            if !removed.is_empty() && f.r#type == "multi_select" {
                sqlx::query("DELETE FROM flow_task_field_values WHERE field_id=? AND business_id=? AND JSON_LENGTH(value_json)=0").bind(f.id).bind(b).execute(&mut *tx).await?;
            }
            f.id
        };
        let saved = load(&mut tx, b, None, Some(id), false)
            .await?
            .pop()
            .ok_or(Error::Missing)?;
        tx.commit().await?;
        Ok(saved)
    }
    pub async fn reorder_fields(&self, b: i64, p: i64, ids: &[i64]) -> Result<Vec<Field>, Error> {
        let mut tx = self.0.begin().await?;
        let mut current = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM flow_custom_fields WHERE business_id=? AND project_id=? FOR UPDATE",
        )
        .bind(b)
        .bind(p)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
        if ids.is_empty() || ids.len() != current.len() || ids.iter().any(|id| !current.remove(id))
        {
            return Err(Error::Invalid("The new order must list every field in this project exactly once. Reload and try again.".into()));
        }
        for (i, id) in ids.iter().enumerate() {
            sqlx::query("UPDATE flow_custom_fields SET sort_order=? WHERE id=? AND business_id=? AND project_id=?").bind(i as i32*10).bind(id).bind(b).bind(p).execute(&mut *tx).await?;
        }
        let rows = load(&mut tx, b, Some(p), None, false).await?;
        tx.commit().await?;
        Ok(rows)
    }
    pub async fn delete_field(&self, b: i64, id: i64) -> Result<i32, Error> {
        let mut tx = self.0.begin().await?;
        let cleared =
            sqlx::query("DELETE FROM flow_task_field_values WHERE field_id=? AND business_id=?")
                .bind(id)
                .bind(b)
                .execute(&mut *tx)
                .await?
                .rows_affected();
        if sqlx::query("DELETE FROM flow_custom_fields WHERE id=? AND business_id=?")
            .bind(id)
            .bind(b)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 0
        {
            return Err(Error::Missing);
        }
        tx.commit().await?;
        Ok(cleared.min(i32::MAX as u64) as i32)
    }
}

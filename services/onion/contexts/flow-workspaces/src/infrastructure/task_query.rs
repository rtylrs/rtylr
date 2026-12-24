use super::Store;
use crate::domain::{
    task_query::{Clause, Query},
    Caller, Page,
};
use sqlx::{types::Json, MySql, QueryBuilder};
use voxie_contracts::contracts::flow::task::v2::types::{FlowTask, ListTasksRequest};
type Sql = QueryBuilder<'static, MySql>;
fn clause(sql: &mut Sql, f: &Clause) {
    let v = &f.values;
    sql.push(" AND ");
    if f.kind == "checkbox" && v[0] != "true" {
        sql.push("NOT ");
    }
    sql.push("EXISTS(SELECT 1 FROM flow_task_field_values fv WHERE fv.task_id=t.id AND fv.business_id=t.business_id AND fv.field_id=").push_bind(f.id);
    match f.kind.as_str() {
        "number" | "date" => {
            let number = f.kind == "number";
            for (i, value) in v.iter().enumerate() {
                if value.is_empty() {
                    continue;
                }
                sql.push(if number {
                    " AND fv.value_number"
                } else {
                    " AND fv.value_date"
                });
                sql.push(if f.op == "eq" {
                    "="
                } else if i == 0 {
                    ">="
                } else {
                    "<="
                });
                if number {
                    sql.push("CAST(")
                        .push_bind(value.clone())
                        .push(" AS DECIMAL(24,6))");
                } else {
                    sql.push_bind(value.clone());
                }
            }
        }
        "checkbox" => {
            sql.push(" AND fv.value_number=1");
        }
        "multi_select" | "person" => {
            sql.push(" AND JSON_OVERLAPS(fv.value_json,")
                .push_bind(Json(v.clone()))
                .push(")");
        }
        _ if f.op == "contains" => {
            let pattern = v[0]
                .replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_");
            sql.push(" AND fv.value_text LIKE ")
                .push_bind(format!("%{pattern}%"))
                .push(" ESCAPE '!'");
        }
        _ => {
            sql.push(" AND fv.value_text IN (");
            let mut items = sql.separated(",");
            for value in v {
                items.push_bind(value.clone());
            }
            sql.push(")");
        }
    }
    sql.push(")");
}
fn scoped(select: &'static str, c: Caller, all: bool, f: &ListTasksRequest, q: &Query) -> Sql {
    let mut sql = Sql::new(select);
    sql.push(" FROM flow_tasks t");
    if let Some(field) = &q.order {
        sql.push(" LEFT JOIN flow_task_field_values sv ON sv.task_id=t.id AND sv.business_id=t.business_id AND sv.field_id=").push_bind(field.id);
    }
    sql.push(" WHERE t.parent_task_id IS NULL AND t.business_id=")
        .push_bind(c.business);
    if let Some(id) = f.project_id.filter(|v| *v != 0) {
        sql.push(" AND t.project_id=").push_bind(id);
    } else {
        sql.push(" AND (t.archived OR NOT EXISTS(SELECT 1 FROM flow_projects p WHERE p.id=t.project_id AND p.archived_at IS NOT NULL))");
    }
    if !all || f.project_id.unwrap_or_default() == 0 {
        sql.push(" AND EXISTS(SELECT 1 FROM flow_projects p WHERE p.id=t.project_id AND (p.created_by=").push_bind(c.user)
        .push(" OR p.owner_id=").push_bind(c.user).push(" OR EXISTS(SELECT 1 FROM flow_project_members pm WHERE pm.project_id=p.id AND pm.user_id=").push_bind(c.user).push(")))");
    }
    if !f.status.is_empty() {
        sql.push(" AND t.status=").push_bind(f.status.clone());
    }
    if !f.priority.is_empty() {
        sql.push(" AND t.priority=").push_bind(f.priority.clone());
    }
    if let Some(user) = f.assignee_id {
        sql.push(" AND t.assignee_id=").push_bind(user);
    }
    if let Some(id) = f.epic_id {
        sql.push(" AND t.epic_id=").push_bind(id);
    } else if f.no_epic {
        sql.push(" AND t.epic_id IS NULL AND t.task_type<>'epic'");
    }
    if !q.types.is_empty() {
        sql.push(" AND t.task_type IN (");
        let mut kinds = sql.separated(",");
        for kind in &q.types {
            kinds.push_bind(kind.clone());
        }
        sql.push(")");
    }
    if let Some(blocked) = f.blocked {
        sql.push(if blocked {
            " AND EXISTS"
        } else {
            " AND NOT EXISTS"
        });
        sql.push("(SELECT 1 FROM flow_task_dependencies d JOIN flow_tasks bt ON bt.id=d.depends_on_task_id AND bt.business_id=d.business_id LEFT JOIN flow_statuses bs ON bs.id=bt.status_id WHERE d.task_id=t.id AND d.business_id=t.business_id AND d.link_type='blocks' AND COALESCE(bs.bucket,bt.status,'todo') NOT IN ('done','cancelled'))");
    }
    for filter in &q.clauses {
        clause(&mut sql, filter)
    }
    sql
}
impl Store {
    pub async fn business_tasks(
        &self,
        c: Caller,
        all: bool,
        f: &ListTasksRequest,
        q: &Query,
        page: &Page,
    ) -> sqlx::Result<(Vec<FlowTask>, i64)> {
        let mut count = scoped("SELECT COUNT(*)", c, all, f, q);
        let mut sql = scoped("SELECT t.id", c, all, f, q);
        sql.push(" ORDER BY ");
        if let Some(field) = &q.order {
            sql.push("sv.id IS NULL,");
            match field.r#type.as_str() {
                "number" | "checkbox" => {
                    sql.push("sv.value_number");
                }
                "date" => {
                    sql.push("sv.value_date");
                }
                "select" if !field.options.is_empty() => {
                    sql.push("FIELD(sv.value_text");
                    for option in &field.options {
                        sql.push(",").push_bind(option.id.clone());
                    }
                    sql.push(")");
                }
                _ => {
                    sql.push("sv.value_text");
                }
            }
            sql.push(if f.sort_dir.eq_ignore_ascii_case("desc") {
                " DESC,"
            } else {
                " ASC,"
            });
        }
        sql.push("t.sort_order,t.created_at LIMIT ")
            .push_bind(page.limit)
            .push(" OFFSET ")
            .push_bind(page.offset().min(i32::MAX.into()));
        let (total, ids) = tokio::try_join!(
            count.build_query_scalar().fetch_one(&self.0),
            sql.build_query_scalar::<i64>().fetch_all(&self.0),
        )?;
        if ids.is_empty() {
            return Ok((vec![], total));
        }
        let (mut tasks, mut values) = tokio::try_join!(
            self.task_page(c.business, c.user, &ids),
            self.field_values(c.business, &ids),
        )?;
        for task in &mut tasks {
            task.focus_pin = false;
            task.field_values = values.remove(&task.id).unwrap_or_default();
        }
        Ok((tasks, total))
    }
}

use super::{
    contracts, pipelines, validate_assignee, Deal, DealFields, GetDealResponse, SalesError,
};
use sqlx::{mysql::MySqlRow, MySqlConnection, MySqlPool, Row};

const SELECT:&str="SELECT d.*,CAST(value AS CHAR) price,CAST(CAST(IF(billing='monthly',12,1)*value AS DECIMAL(16,2)) AS CHAR) amount,CAST(UNIX_TIMESTAMP(closed_at) AS SIGNED) closed,CAST(UNIX_TIMESTAMP(last_activity_at) AS SIGNED) activity,CAST(UNIX_TIMESTAMP(stage_changed_at) AS SIGNED) changed,CAST(UNIX_TIMESTAMP(created_at) AS SIGNED) created FROM crm_deals d WHERE business_id=?";
fn record(r: MySqlRow) -> sqlx::Result<Deal> {
    let date = |key: &str| {
        r.try_get::<Option<chrono::NaiveDate>, _>(key)
            .map(|v| v.map(|d| d.to_string()))
    };
    Ok(Deal {
        id: r.try_get("id")?,
        pipeline_id: r.try_get("pipeline_id")?,
        stage_id: r.try_get("stage_id")?,
        title: r.try_get("title")?,
        lead_id: r.try_get("lead_id")?,
        customer_id: r.try_get("customer_id")?,
        company_id: r.try_get("company_id")?,
        contact_name: r.try_get("contact_name")?,
        company_name: r.try_get("company_name")?,
        value: r.try_get("price")?,
        billing: r.try_get("billing")?,
        amount: r.try_get("amount")?,
        expected_close_date: date("expected_close_date")?,
        assigned_to: r.try_get("assigned_to")?,
        source: r.try_get("source")?,
        status: r.try_get("status")?,
        lost_reason: r
            .try_get::<Option<String>, _>("lost_reason")?
            .unwrap_or_default(),
        closed_at: r.try_get("closed")?,
        notes: r.try_get::<Option<String>, _>("notes")?.unwrap_or_default(),
        last_activity_at: r.try_get("activity")?,
        next_follow_up: date("next_follow_up")?,
        stage_changed_at: r.try_get("changed")?,
        created_at: r.try_get("created")?,
    })
}
async fn read(c: &mut MySqlConnection, b: i64, id: i64) -> Result<Deal, SalesError> {
    let r = sqlx::query(&format!("{SELECT} AND id=?"))
        .bind(b)
        .bind(id)
        .fetch_optional(c)
        .await?
        .ok_or(SalesError::MissingDeal)?;
    Ok(record(r)?)
}
pub async fn detail(pool: &MySqlPool, b: i64, id: i64) -> Result<GetDealResponse, SalesError> {
    let mut c = pool.acquire().await?;
    let deal = read(&mut c, b, id).await?;
    let contract = contracts::latest(&mut c, b, id).await?.map(Box::new);
    Ok(GetDealResponse {
        deal: Some(Box::new(deal)),
        contract,
    })
}
async fn stage(
    c: &mut MySqlConnection,
    b: i64,
    p: Option<i64>,
    stage: Option<i64>,
) -> Result<(i64, i64, String), SalesError> {
    if let Some(id) = stage {
        let (pipeline,kind)=sqlx::query_as::<_,(i64,String)>("SELECT pipeline_id,kind FROM crm_pipeline_stages WHERE business_id=? AND id=? FOR UPDATE").bind(b).bind(id).fetch_optional(c).await?.ok_or(SalesError::MissingStage)?;
        if p.is_some_and(|v| v != pipeline) {
            return Err(SalesError::MissingStage);
        }
        return Ok((pipeline, id, kind));
    }
    let pipeline=sqlx::query_scalar::<_,i64>("SELECT id FROM crm_pipelines WHERE business_id=? AND (? IS NULL OR id=?) ORDER BY default_marker DESC,position,id LIMIT 1 FOR UPDATE").bind(b).bind(p).bind(p).fetch_optional(&mut *c).await?.ok_or(SalesError::MissingPipeline)?;
    let id=sqlx::query_scalar::<_,i64>("SELECT id FROM crm_pipeline_stages WHERE business_id=? AND pipeline_id=? AND kind='open' ORDER BY position,id LIMIT 1 FOR UPDATE").bind(b).bind(pipeline).fetch_optional(c).await?.ok_or(SalesError::MissingStage)?;
    Ok((pipeline, id, "open".into()))
}
pub async fn save(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: Option<i64>,
    f: DealFields,
) -> Result<(Option<i64>, Deal, String), SalesError> {
    let mut c = pool.acquire().await?;
    validate_assignee(&mut c, b, f.assigned_to).await?;
    drop(c);
    if id.is_none() && f.pipeline_id.is_none() && f.stage_id.is_none() {
        pipelines::list(pool, b).await?;
    }
    let mut tx = pool.begin().await?;
    let previous = if let Some(id) = id {
        sqlx::query_scalar::<_, Option<i64>>(
            "SELECT assigned_to FROM crm_deals WHERE business_id=? AND id=? FOR UPDATE",
        )
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SalesError::MissingDeal)?
    } else {
        None
    };
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(if id.is_some() {
        "UPDATE crm_deals SET "
    } else {
        "INSERT INTO crm_deals SET "
    });
    if id.is_none() {
        let (pipeline, stage, kind) = stage(&mut tx, b, f.pipeline_id, f.stage_id).await?;
        q.push("owner_id=")
            .push_bind(actor)
            .push(",business_id=")
            .push_bind(b)
            .push(",pipeline_id=")
            .push_bind(pipeline)
            .push(",stage_id=")
            .push_bind(stage)
            .push(",closed_at=IF(")
            .push_bind(kind == "open")
            .push(",NULL,CURRENT_TIMESTAMP),status=")
            .push_bind(kind)
            .push(",");
    }
    q.push("title=")
        .push_bind(f.title)
        .push(",contact_name=")
        .push_bind(f.contact_name)
        .push(",company_name=")
        .push_bind(f.company_name)
        .push(",value=")
        .push_bind(f.value)
        .push(",billing=")
        .push_bind(f.billing)
        .push(",expected_close_date=NULLIF(")
        .push_bind(f.expected_close_date)
        .push(",''),assigned_to=")
        .push_bind(f.assigned_to)
        .push(",source=")
        .push_bind(f.source)
        .push(",notes=NULLIF(")
        .push_bind(f.notes)
        .push(",'')");
    if let Some(id) = id {
        q.push(" WHERE business_id=")
            .push_bind(b)
            .push(" AND id=")
            .push_bind(id);
    }
    let result = q.build().execute(&mut *tx).await?;
    let id = match id {
        Some(id) => id,
        None => result
            .last_insert_id()
            .try_into()
            .map_err(|_| SalesError::Storage)?,
    };
    let deal = read(&mut tx, b, id).await?;
    let pipeline = sqlx::query_scalar::<_, String>(
        "SELECT name FROM crm_pipelines WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(deal.pipeline_id)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_default();
    tx.commit().await?;
    Ok((previous, deal, pipeline))
}
pub async fn delete(pool: &MySqlPool, b: i64, id: i64) -> Result<(), SalesError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM crm_deals WHERE business_id=? AND id=? FOR UPDATE")
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SalesError::MissingDeal)?;
    if sqlx::query("SELECT id FROM crm_contracts WHERE business_id=? AND deal_id=? LIMIT 1")
        .bind(b)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
    {
        return Err(SalesError::DealHasContract);
    }
    for sql in ["DELETE FROM crm_tasks WHERE business_id=? AND deal_id=?","DELETE FROM crm_touchpoints WHERE business_id=? AND deal_id=?","UPDATE crm_leads SET deal_id=NULL,status='connected',converted_at=NULL WHERE business_id=? AND deal_id=?","DELETE FROM crm_deals WHERE business_id=? AND id=?"]{
        sqlx::query(sql).bind(b).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
use crate::domain::deals::{win_terms, Moved, Transition};
pub async fn transition(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: i64,
    change: Transition,
) -> Result<Moved, SalesError> {
    let mut tx = pool.begin().await?;
    let explicit = if let Transition::Move(target) = &change {
        let target = stage(&mut tx, b, None, Some(*target)).await?;
        if target.2 != "open" {
            return Err(SalesError::Invalid(
                "use win or lose to close a deal".into(),
            ));
        }
        Some(target)
    } else {
        None
    };
    let before = record(
        sqlx::query(&format!("{SELECT} AND id=? FOR UPDATE"))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(SalesError::MissingDeal)?,
    )?;
    let (pipeline_id, stage_id, kind) = if let Some(target) = explicit {
        target
    } else if let Transition::Reopen(target) = &change {
        let target = stage(&mut tx, b, Some(before.pipeline_id), *target).await?;
        if target.2 != "open" {
            return Err(SalesError::Invalid(
                "reopen a deal into an open stage".into(),
            ));
        }
        target
    } else {
        let kind = if matches!(&change, Transition::Win(_)) {
            "won"
        } else {
            "lost"
        };
        let target=sqlx::query_scalar::<_,i64>("SELECT id FROM crm_pipeline_stages WHERE business_id=? AND pipeline_id=? AND kind=? ORDER BY position,id LIMIT 1 FOR UPDATE").bind(b).bind(before.pipeline_id).bind(kind).fetch_optional(&mut *tx).await?.ok_or(SalesError::MissingStage)?;
        (before.pipeline_id, target, kind.into())
    };
    let (pipeline,stage)=sqlx::query_as::<_,(String,String)>("SELECT p.name,s.name FROM crm_pipelines p JOIN crm_pipeline_stages s ON s.business_id=p.business_id AND s.pipeline_id=p.id WHERE p.business_id=? AND p.id=? AND s.id=?").bind(b).bind(pipeline_id).bind(stage_id).fetch_optional(&mut *tx).await?.ok_or(SalesError::MissingPipeline)?;
    let changed = stage_id != before.stage_id;
    let reason = match &change {
        Transition::Lose(r) if changed => r.as_str(),
        Transition::Lose(_) => before.lost_reason.as_str(),
        _ => "",
    };
    sqlx::query("UPDATE crm_deals SET pipeline_id=?,stage_id=?,closed_at=CASE WHEN ? THEN NULL WHEN ? THEN CURRENT_TIMESTAMP ELSE closed_at END,status=?,lost_reason=NULLIF(?,''),stage_changed_at=IF(?,CURRENT_TIMESTAMP,stage_changed_at),last_activity_at=IF(?,GREATEST(COALESCE(last_activity_at,CURRENT_TIMESTAMP),CURRENT_TIMESTAMP),last_activity_at) WHERE business_id=? AND id=?")
        .bind(pipeline_id).bind(stage_id).bind(kind=="open").bind(kind!=before.status).bind(&kind).bind(reason).bind(changed).bind(changed).bind(b).bind(id).execute(&mut *tx).await?;
    if changed {
        let from = sqlx::query_scalar::<_, String>(
            "SELECT name FROM crm_pipeline_stages WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(before.stage_id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_default();
        #[derive(serde::Serialize)]
        struct Notes<'a> {
            #[serde(skip_serializing_if = "str::is_empty")]
            from: &'a str,
            #[serde(skip_serializing_if = "str::is_empty")]
            to: &'a str,
            #[serde(skip_serializing_if = "str::is_empty")]
            reason: &'a str,
        }
        let notes = onion_platform::json::encode_go_json(&Notes {
            from: &from,
            to: &stage,
            reason,
        })
        .map_err(|_| SalesError::Storage)?;
        let notes = std::str::from_utf8(&notes)
            .map_err(|_| SalesError::Storage)?
            .trim_end();
        sqlx::query("INSERT INTO crm_touchpoints(owner_id,business_id,deal_id,customer_id,type,outcome,notes,created_by,occurred_at) VALUES(?,?,?,?,'stage_change',?,?,?,CURRENT_TIMESTAMP)").bind(actor).bind(b).bind(id).bind(before.customer_id).bind(&kind).bind(notes).bind(actor).execute(&mut *tx).await?;
    }
    let contract = if let Transition::Win(Some(fields)) = change {
        Some(contracts::write(&mut tx, b, actor, None, win_terms(*fields, &before)?).await?)
    } else {
        None
    };
    let deal = read(&mut tx, b, id).await?;
    tx.commit().await?;
    Ok(Moved {
        deal,
        contract,
        pipeline,
        stage,
    })
}

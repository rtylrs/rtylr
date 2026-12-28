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
        products: r
            .try_get::<Option<
                sqlx::types::Json<
                    Box<voxie_contracts::contracts::crm::sales::v1::types::DealProducts>,
                >,
            >, _>("products")?
            .map(|v| v.0),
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
use super::{
    Board, GetDealBoardResponse, GetDealStatsResponse, ListDealsRequest, ListDealsResponse,
};
use crate::domain::{search::split, timeline::Cursor, work::date};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use onion_platform::money::{format_cents, from_string};
use voxie_contracts::contracts::crm::sales::v1::types::BoardColumn;
type Query<'a> = sqlx::QueryBuilder<sqlx::MySql>;
fn criteria(q: &mut Query<'_>, b: i64, filter: Board, search: &str) {
    q.push_bind(b);
    if let Some(p) = filter.pipeline {
        q.push(" AND pipeline_id=").push_bind(p);
    }
    if let Some(a) = filter.assigned {
        q.push(" AND COALESCE(assigned_to,0)=").push_bind(a);
    }
    if !search.trim().is_empty() {
        let (pattern, _) = super::search::patterns(search);
        q.push(" AND (title LIKE ")
            .push_bind(pattern.clone())
            .push(" OR company_name LIKE ")
            .push_bind(pattern.clone())
            .push(" OR contact_name LIKE ")
            .push_bind(pattern)
            .push(")");
    }
}
pub async fn list(
    pool: &MySqlPool,
    b: i64,
    mut f: ListDealsRequest,
) -> Result<ListDealsResponse, SalesError> {
    let column = f.sort == "stage";
    if column {
        f.pipeline_id = Some(
            sqlx::query_scalar(
                "SELECT pipeline_id FROM crm_pipeline_stages WHERE business_id=? AND id=?",
            )
            .bind(b)
            .bind(f.stage_id)
            .fetch_optional(pool)
            .await?
            .ok_or(SalesError::MissingStage)?,
        );
    }
    let mut statuses = split(&f.statuses);
    if statuses
        .iter()
        .any(|s| !matches!(s.as_str(), "won" | "lost" | "open"))
    {
        return Err(SalesError::Invalid("unknown deal status".into()));
    }
    statuses.sort();
    statuses.dedup();
    let cursor = Cursor::decode(&f.cursor, &f.sort)?;
    let filter = |q: &mut Query<'_>| {
        criteria(
            q,
            b,
            Board {
                pipeline: f.pipeline_id,
                assigned: f.assigned_to,
            },
            &f.search,
        );
        if let Some(id) = f.stage_id {
            q.push(" AND stage_id=").push_bind(id);
        }
        if !statuses.is_empty() {
            q.push(" AND status IN (");
            let mut args = q.separated(",");
            for s in &statuses {
                args.push_bind(s.clone());
            }
            q.push(")");
        }
    };
    let mut q = Query::new(SELECT.trim_end_matches('?'));
    filter(&mut q);
    let key = match f.sort.as_str() {
        "value" => "value*IF(billing='monthly',12,1)",
        "close_date" => "COALESCE(expected_close_date,'9999-12-31')",
        _ => "created_at",
    };
    let asc = f.sort == "close_date";
    if let Some(c) = cursor {
        q.push(" AND (")
            .push(key)
            .push(if asc { ",id)>(" } else { ",id)<(" });
        match f.sort.as_str() {
            "close_date" => {
                q.push_bind(
                    date(&c.v).ok_or_else(|| SalesError::Invalid("Invalid cursor".into()))?,
                );
            }
            "value" => {
                q.push("CAST(").push_bind(c.v).push(" AS DECIMAL(16,2))");
            }
            _ => {
                q.push_bind(c.at()?);
            }
        }
        q.push(",").push_bind(c.id).push(")");
    }
    q.push(" ORDER BY ")
        .push(key)
        .push(if asc {
            ",id LIMIT "
        } else {
            " DESC,id DESC LIMIT "
        })
        .push_bind(f.limit + 1);
    let total = async {
        if column {
            return Ok(0);
        }
        let mut count = Query::new("SELECT COUNT(*) FROM crm_deals WHERE business_id=");
        filter(&mut count);
        count.build_query_scalar::<i64>().fetch_one(pool).await
    };
    let (mut rows, total) = tokio::try_join!(q.build().fetch_all(pool), total)?;
    let more = rows.len() > f.limit as usize;
    rows.truncate(f.limit as usize);
    let deals = rows
        .into_iter()
        .map(record)
        .collect::<sqlx::Result<Vec<_>>>()?;
    let mut next_cursor = String::new();
    if let Some(last) = deals.last().filter(|_| more) {
        let v = match f.sort.as_str() {
            "close_date" => last
                .expected_close_date
                .clone()
                .unwrap_or_else(|| "9999-12-31".into()),
            "value" => last.amount.clone(),
            _ => chrono::DateTime::from_timestamp(last.created_at, 0)
                .ok_or(SalesError::Storage)?
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
        };
        next_cursor = Cursor::encode(&f.sort, v, last.id);
    }
    Ok(ListDealsResponse {
        deals,
        total,
        next_cursor,
    })
}
pub async fn board(
    pool: &MySqlPool,
    b: i64,
    mut f: Board,
    search: String,
) -> Result<GetDealBoardResponse, SalesError> {
    let pipelines = if f.pipeline.is_none() {
        pipelines::list(pool, b).await?
    } else {
        pipelines::load(&mut *pool.acquire().await?, b).await?
    };
    let index = if let Some(id) = f.pipeline {
        pipelines
            .iter()
            .position(|p| p.id == id)
            .ok_or(SalesError::MissingPipeline)?
    } else {
        pipelines.iter().position(|p| p.is_default).unwrap_or(0)
    };
    let pipeline = pipelines
        .into_iter()
        .nth(index)
        .ok_or(SalesError::MissingPipeline)?;
    f.pipeline = Some(pipeline.id);
    let mut q=Query::new("SELECT stage_id,COUNT(*),CAST(SUM(value*IF(billing='monthly',12,1)*100) AS SIGNED) FROM crm_deals WHERE business_id=");
    criteria(&mut q, b, f, &search);
    let totals = q
        .push(" GROUP BY stage_id")
        .build_query_as::<(i64, i64, i64)>()
        .fetch_all(pool)
        .await?;
    let mut columns = Vec::new();
    for stage in &pipeline.stages {
        let (_, deals, cents) = totals
            .iter()
            .find(|t| t.0 == stage.id)
            .copied()
            .unwrap_or_default();
        let weighted = (i128::from(cents) * i128::from(stage.probability) / 100) as i64;
        columns.push(BoardColumn {
            stage: Some(Box::new(stage.clone())),
            deals,
            amount: format_cents(cents),
            weighted_amount: format_cents(weighted),
        });
    }
    Ok(GetDealBoardResponse {
        pipeline: Some(Box::new(pipeline)),
        columns,
    })
}
pub async fn stats(
    pool: &MySqlPool,
    b: i64,
    mut f: Board,
    (today, offset): (NaiveDate, Duration),
) -> Result<GetDealStatsResponse, SalesError> {
    let summary = board(pool, b, f, String::new()).await?;
    f.pipeline = Some(summary.pipeline.ok_or(SalesError::MissingPipeline)?.id);
    let (mut open_deals, mut amount, mut weighted) = (0, 0, 0);
    for col in summary.columns {
        if col.stage.is_some_and(|s| s.kind == "open") {
            open_deals += col.deals;
            amount += from_string(&col.amount).ok_or(SalesError::Storage)?;
            weighted += from_string(&col.weighted_amount).ok_or(SalesError::Storage)?;
        }
    }
    let month = today
        .with_day(1)
        .ok_or(SalesError::Storage)?
        .and_time(NaiveTime::MIN)
        - offset;
    let quarter = today.and_time(NaiveTime::MIN) - offset - Duration::days(90);
    let mut q = Query::new("SELECT COUNT(IF(status='won' AND closed_at>=");
    q.push_bind(month).push(",1,NULL)),CAST(COALESCE(SUM(IF(status='won' AND closed_at>=").push_bind(month).push(",value*IF(billing='monthly',12,1)*100,0)),0) AS SIGNED),COUNT(*),COUNT(IF(status='won',1,NULL)),CAST(COALESCE(SUM(IF(status='won',value*IF(billing='monthly',12,1)*100,0)),0) AS SIGNED),CAST(CAST(COALESCE(AVG(IF(status='won',DATEDIFF(closed_at,created_at),NULL)),0) AS DECIMAL(10,1)) AS DOUBLE) FROM crm_deals WHERE business_id=");
    criteria(&mut q, b, f, "");
    let (won_this_month, monthly, closed, won, total, average_days_to_win) = q
        .push(" AND status IN ('won','lost') AND closed_at>=")
        .push_bind(quarter)
        .build_query_as::<(i64, i64, i64, i64, i64, f64)>()
        .fetch_one(pool)
        .await?;
    Ok(GetDealStatsResponse {
        open_deals,
        open_amount: format_cents(amount),
        weighted_amount: format_cents(weighted),
        won_this_month,
        won_amount_this_month: format_cents(monthly),
        win_rate: if closed == 0 {
            0.0
        } else {
            won as f64 * 100.0 / closed as f64
        },
        closed_deals: closed,
        average_days_to_win,
        average_won_amount: format_cents(total.checked_div(won).unwrap_or(0)),
    })
}
async fn read(c: &mut MySqlConnection, b: i64, id: i64) -> Result<Deal, SalesError> {
    let r = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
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
    let result = write(&mut tx, b, actor, id, f, None).await?;
    tx.commit().await?;
    Ok(result)
}
async fn write(
    tx: &mut MySqlConnection,
    b: i64,
    actor: i64,
    id: Option<i64>,
    f: DealFields,
    lead: Option<&super::Record>,
) -> Result<(Option<i64>, Deal, String), SalesError> {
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
        let (pipeline, stage, mut kind) = stage(tx, b, f.pipeline_id, f.stage_id).await?;
        if let Some(l) = lead {
            kind = "open".into();
            let last = l
                .last_activity_at
                .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
                .map(|d| d.naive_utc());
            q.push("lead_id=")
                .push_bind(l.id)
                .push(",customer_id=")
                .push_bind(l.customer_id)
                .push(",company_id=")
                .push_bind(l.company_id)
                .push(",last_activity_at=")
                .push_bind(last)
                .push(",");
        }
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
    if let Some(products) = f.products {
        q.push("products=")
            .push_bind(sqlx::types::Json(products))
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
    if let Some(l) = lead {
        sqlx::query(
            "UPDATE crm_tasks SET deal_id=? WHERE business_id=? AND lead_id=? AND deal_id IS NULL",
        )
        .bind(id)
        .bind(b)
        .bind(l.id)
        .execute(&mut *tx)
        .await?;
        onion_follow_ups::refresh(tx, b, None, Some(id)).await?;
    }
    let deal = read(tx, b, id).await?;
    let pipeline = sqlx::query_scalar::<_, String>(
        "SELECT name FROM crm_pipelines WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(deal.pipeline_id)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_default();
    Ok((previous, deal, pipeline))
}
pub async fn convert(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: i64,
    fields: Option<DealFields>,
) -> Result<(super::ConvertLeadResponse, String), SalesError> {
    use onion_platform::booking_outbox::{contact_dedupe_key, contact_payload, CustomerContact};
    if let Some(f) = &fields {
        validate_assignee(&mut *pool.acquire().await?, b, f.assigned_to).await?;
        if f.stage_id.is_none() && f.pipeline_id.is_none() {
            pipelines::list(pool, b).await?;
        }
    }
    let mut tx = pool.begin().await?;
    let select = format!("{} AND id=? FOR UPDATE", super::LEADS);
    let mut lead = super::record(
        sqlx::query(sqlx::AssertSqlSafe(select.as_str()))
            .bind(b)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(SalesError::Missing)?,
    )?;
    if lead.status == "qualified" {
        return Err(SalesError::Converted);
    }
    lead.company_id = if lead.company_name.is_empty() {
        None
    } else {
        let existing = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM crm_companies WHERE business_id=? AND name=? ORDER BY id LIMIT 1",
        )
        .bind(b)
        .bind(&lead.company_name)
        .fetch_optional(&mut *tx)
        .await?;
        match existing {
            Some(found) => Some(found),
            None => {
                let result=sqlx::query("INSERT INTO crm_companies(business_id,owner_id,name,website,industry,size,city,country,assigned_to) VALUES(?,?,?,NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),NULLIF(?,''),?)")
                    .bind(b).bind(actor).bind(&lead.company_name).bind(&lead.website).bind(&lead.industry).bind(&lead.size).bind(&lead.city).bind(&lead.country).bind(lead.assigned_to).execute(&mut *tx).await?;
                Some(
                    result
                        .last_insert_id()
                        .try_into()
                        .map_err(|_| SalesError::Storage)?,
                )
            }
        }
    };
    let person = format!("{} {}", lead.first_name, lead.last_name)
        .trim()
        .to_owned();
    let (deal, pipeline) = if let Some(mut f) = fields {
        f.assigned_to = f.assigned_to.or(lead.assigned_to);
        f.contact_name = person.clone();
        f.company_name = lead.company_name.clone();
        f.source = lead.source.clone();
        let (_, deal, pipeline) = write(&mut tx, b, actor, None, f, Some(&lead)).await?;
        (Some(Box::new(deal)), pipeline)
    } else {
        (None, String::new())
    };
    sqlx::query("UPDATE crm_leads SET status='qualified',disqualify_reason=NULL,company_id=?,deal_id=?,converted_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?")
        .bind(lead.company_id).bind(deal.as_ref().map(|d|d.id)).bind(b).bind(id).execute(&mut *tx).await?;
    if lead.customer_id.is_none()
        && !(person.is_empty() && lead.email.is_empty() && lead.phone.is_empty())
    {
        let payload = contact_payload(&CustomerContact {
            name: if person.is_empty() {
                &lead.company_name
            } else {
                &person
            },
            email: &lead.email,
            phone: &lead.phone,
        });
        let key = contact_dedupe_key("crm_lead", id, &payload);
        sqlx::query("INSERT INTO crm_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at) VALUES(?,'customer_contact_captured','crm_lead',?,?,?,CURRENT_TIMESTAMP) ON DUPLICATE KEY UPDATE id=id").bind(b).bind(id).bind(payload).bind(key).execute(&mut *tx).await?;
    }
    let lead = super::record(
        sqlx::query(sqlx::AssertSqlSafe(select.as_str()))
            .bind(b)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?,
    )?;
    tx.commit().await?;
    Ok((
        super::ConvertLeadResponse {
            lead: Some(Box::new(lead)),
            deal,
        },
        pipeline,
    ))
}
pub async fn delete(pool: &MySqlPool, b: i64, id: i64) -> Result<(), SalesError> {
    for _ in 0..super::work::DELETE_TRIES {
        if delete_once(pool, b, id).await? {
            return Ok(());
        }
    }
    Err(SalesError::Busy)
}
/// Returns false, and changes nothing, when a task got its Work task after the first read.
async fn delete_once(pool: &MySqlPool, b: i64, id: i64) -> Result<bool, SalesError> {
    let seen = super::work::linked(pool, b, "deal_id", &[id], false).await?;
    let mut tx = pool.begin().await?;
    let work = onion_follow_ups::lock_tasks(&mut tx, b, &seen).await?;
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
    let mut gone = super::work::linked(&mut *tx, b, "deal_id", &[id], true).await?;
    if gone.iter().any(|task| !seen.contains(task)) {
        tx.rollback().await?;
        return Ok(false);
    }
    gone.retain(|task| work.contains(task));
    for sql in ["DELETE FROM crm_tasks WHERE business_id=? AND deal_id=?","DELETE FROM crm_touchpoints WHERE business_id=? AND deal_id=?","UPDATE crm_leads SET deal_id=NULL,status='connected',converted_at=NULL WHERE business_id=? AND deal_id=?","DELETE FROM crm_deals WHERE business_id=? AND id=?"]{
        sqlx::query(sql).bind(b).bind(id).execute(&mut *tx).await?;
    }
    onion_follow_ups::release(&mut tx, b, &gone).await?;
    tx.commit().await?;
    Ok(true)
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
        sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=? FOR UPDATE")))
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
        changed,
        deal,
        contract,
        pipeline,
        stage,
    })
}

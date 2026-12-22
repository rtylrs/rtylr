use super::{Pipeline, PipelineFields, SalesError};
use crate::domain::pipelines::defaults;
use sqlx::{MySqlConnection, MySqlPool};
use voxie_contracts::contracts::crm::sales::v1::types::{Stage, StageFields};

pub(super) async fn load(c: &mut MySqlConnection, b: i64) -> sqlx::Result<Vec<Pipeline>> {
    let rows = sqlx::query_as::<_, (i64, String, Option<i8>)>(
        "SELECT id,name,default_marker FROM crm_pipelines WHERE business_id=? ORDER BY position,id",
    )
    .bind(b)
    .fetch_all(&mut *c)
    .await?;
    let mut pipelines: Vec<_> = rows
        .into_iter()
        .map(|(id, name, marker)| Pipeline {
            id,
            name,
            is_default: marker == Some(1),
            stages: Vec::new(),
        })
        .collect();
    let stages=sqlx::query_as::<_,(i64,i64,String,i32,u8,String)>("SELECT id,pipeline_id,name,position,probability,kind FROM crm_pipeline_stages WHERE business_id=? ORDER BY pipeline_id,position,id").bind(b).fetch_all(c).await?;
    for (id, pipeline_id, name, position, probability, kind) in stages {
        if let Some(p) = pipelines.iter_mut().find(|p| p.id == pipeline_id) {
            p.stages.push(Stage {
                id,
                pipeline_id,
                name,
                position,
                probability: i32::from(probability),
                kind,
            });
        }
    }
    Ok(pipelines)
}
async fn add(
    c: &mut MySqlConnection,
    b: i64,
    p: i64,
    index: usize,
    s: &StageFields,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO crm_pipeline_stages(business_id,pipeline_id,name,position,probability,kind) VALUES(?,?,?,?,?,?)").bind(b).bind(p).bind(&s.name).bind(index as i32).bind(s.probability).bind(&s.kind).execute(c).await?;
    Ok(())
}
/// Adds the stages of a new pipeline, in order.
async fn add_all(
    c: &mut MySqlConnection,
    b: i64,
    p: i64,
    stages: &[StageFields],
) -> sqlx::Result<()> {
    if stages.is_empty() {
        return Ok(());
    }
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO crm_pipeline_stages(business_id,pipeline_id,name,position,probability,kind) ",
    );
    q.push_values(stages.iter().enumerate(), |mut row, (index, s)| {
        row.push_bind(b)
            .push_bind(p)
            .push_bind(&s.name)
            .push_bind(index as i32)
            .push_bind(s.probability)
            .push_bind(&s.kind);
    });
    q.build().execute(c).await?;
    Ok(())
}
pub async fn list(pool: &MySqlPool, b: i64) -> Result<Vec<Pipeline>, SalesError> {
    let mut tx = pool.begin().await?;
    let existing = load(&mut tx, b).await?;
    if !existing.is_empty() {
        tx.commit().await?;
        return Ok(existing);
    }
    let p = defaults();
    let r=sqlx::query("INSERT IGNORE INTO crm_pipelines(business_id,name,position,default_marker) VALUES(?,?,0,1)").bind(b).bind(p.name).execute(&mut *tx).await?;
    if r.rows_affected() > 0 {
        let id = r
            .last_insert_id()
            .try_into()
            .map_err(|_| SalesError::Storage)?;
        add_all(&mut tx, b, id, &p.stages).await?;
    }
    tx.commit().await?;
    Ok(load(&mut *pool.acquire().await?, b).await?)
}
async fn lock(c: &mut MySqlConnection, b: i64, id: i64) -> Result<bool, SalesError> {
    let marker = sqlx::query_scalar::<_, Option<i8>>(
        "SELECT default_marker FROM crm_pipelines WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(b)
    .bind(id)
    .fetch_optional(c)
    .await?
    .ok_or(SalesError::MissingPipeline)?;
    Ok(marker == Some(1))
}
pub async fn save(
    pool: &MySqlPool,
    b: i64,
    id: Option<i64>,
    p: PipelineFields,
) -> Result<Pipeline, SalesError> {
    let mut tx = pool.begin().await?;
    let pipeline = if let Some(id) = id {
        lock(&mut tx, b, id).await?;
        sqlx::query("UPDATE crm_pipelines SET name=? WHERE business_id=? AND id=?")
            .bind(&p.name)
            .bind(b)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let existing=sqlx::query_as::<_,(i64,String)>("SELECT id,kind FROM crm_pipeline_stages WHERE business_id=? AND pipeline_id=? FOR UPDATE").bind(b).bind(id).fetch_all(&mut *tx).await?;
        for (i, s) in p.stages.iter().enumerate() {
            if let Some(stage) = s.id {
                let (_, kind) = existing
                    .iter()
                    .find(|(k, _)| *k == stage)
                    .ok_or(SalesError::MissingStage)?;
                if kind != &s.kind {
                    return Err(SalesError::Invalid("a stage's kind cannot change".into()));
                }
                sqlx::query("UPDATE crm_pipeline_stages SET name=?,position=?,probability=? WHERE id=? AND business_id=? AND pipeline_id=?").bind(&s.name).bind(i as i32).bind(s.probability).bind(stage).bind(b).bind(id).execute(&mut *tx).await?;
            } else {
                add(&mut tx, b, id, i, s).await?;
            }
        }
        for (stage, _) in existing {
            if p.stages.iter().any(|s| s.id == Some(stage)) {
                continue;
            }
            if sqlx::query(
                "SELECT id FROM crm_deals WHERE business_id=? AND stage_id=? LIMIT 1 FOR UPDATE",
            )
            .bind(b)
            .bind(stage)
            .fetch_optional(&mut *tx)
            .await?
            .is_some()
            {
                return Err(SalesError::StageInUse);
            }
            sqlx::query(
                "DELETE FROM crm_pipeline_stages WHERE business_id=? AND pipeline_id=? AND id=?",
            )
            .bind(b)
            .bind(id)
            .bind(stage)
            .execute(&mut *tx)
            .await?;
        }
        id
    } else {
        let count =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM crm_pipelines WHERE business_id=?")
                .bind(b)
                .fetch_one(&mut *tx)
                .await?;
        let r = sqlx::query("INSERT INTO crm_pipelines(business_id,name,position) VALUES(?,?,?)")
            .bind(b)
            .bind(&p.name)
            .bind(count)
            .execute(&mut *tx)
            .await?;
        let id = r
            .last_insert_id()
            .try_into()
            .map_err(|_| SalesError::Storage)?;
        add_all(&mut tx, b, id, &p.stages).await?;
        id
    };
    let saved = load(&mut tx, b)
        .await?
        .into_iter()
        .find(|p| p.id == pipeline)
        .ok_or(SalesError::MissingPipeline)?;
    tx.commit().await?;
    Ok(saved)
}
pub async fn delete(pool: &MySqlPool, b: i64, id: i64) -> Result<(), SalesError> {
    let mut tx = pool.begin().await?;
    if lock(&mut tx, b, id).await? {
        return Err(SalesError::Invalid(
            "the default pipeline cannot be deleted".into(),
        ));
    }
    if sqlx::query(
        "SELECT id FROM crm_deals WHERE business_id=? AND pipeline_id=? LIMIT 1 FOR UPDATE",
    )
    .bind(b)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .is_some()
    {
        return Err(SalesError::PipelineInUse);
    }
    sqlx::query("DELETE FROM crm_pipeline_stages WHERE business_id=? AND pipeline_id=?")
        .bind(b)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM crm_pipelines WHERE business_id=? AND id=? AND default_marker IS NULL",
    )
    .bind(b)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

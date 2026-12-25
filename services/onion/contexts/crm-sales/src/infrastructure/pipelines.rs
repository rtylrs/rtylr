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
        let mut kept = Vec::new();
        for (i, s) in p.stages.iter().enumerate() {
            if let Some(stage) = s.id {
                let (_, kind) = existing
                    .iter()
                    .find(|(k, _)| *k == stage)
                    .ok_or(SalesError::MissingStage)?;
                if kind != &s.kind {
                    return Err(SalesError::Invalid("a stage's kind cannot change".into()));
                }
                kept.retain(|k: &serde_json::Value| k["id"] != stage);
                kept.push(serde_json::json!({"id":stage,"name":s.name,"position":i,"probability":s.probability}));
            }
        }
        if !kept.is_empty() {
            sqlx::query("UPDATE crm_pipeline_stages s JOIN JSON_TABLE(?,'$[*]' COLUMNS(id BIGINT PATH '$.id',name TEXT PATH '$.name',position INT PATH '$.position',probability INT PATH '$.probability')) j ON j.id=s.id SET s.name=j.name,s.position=j.position,s.probability=j.probability WHERE s.business_id=? AND s.pipeline_id=?")
                .bind(sqlx::types::Json(kept)).bind(b).bind(id).execute(&mut *tx).await?;
        }
        for (i, s) in p.stages.iter().enumerate().filter(|(_, s)| s.id.is_none()) {
            add(&mut tx, b, id, i, s).await?;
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

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn saving_stages_keeps_their_ids_and_applies_the_new_order() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_303;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || async {
        for table in ["crm_pipeline_stages", "crm_pipelines"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=?"
            )))
            .bind(BUSINESS)
            .execute(&pool)
            .await?;
        }
        sqlx::Result::Ok(())
    };
    clear().await?;
    let stage = |id, name: &str, probability, kind: &str| StageFields {
        id,
        name: name.into(),
        probability,
        kind: kind.into(),
    };
    let fields = |stages| PipelineFields {
        name: "Sales".into(),
        stages,
    };
    let created = fields(vec![
        stage(None, "New", 10, "open"),
        stage(None, "Old", 20, "open"),
        stage(None, "Won", 100, "won"),
        stage(None, "Lost", 0, "lost"),
    ]);
    let other = save(&pool, BUSINESS, None, created.clone()).await.unwrap();
    let before = save(&pool, BUSINESS, None, created).await.unwrap();
    let ids: Vec<_> = before.stages.iter().map(|s| s.id).collect();
    let after = fields(vec![
        stage(None, "First", 5, "open"),
        stage(Some(ids[0]), "Caf\u{e9} \"meeting\"", 35, "open"),
        stage(Some(ids[3]), "Lost", 0, "lost"),
        stage(Some(ids[2]), "Won", 100, "won"),
    ]);
    let saved = save(&pool, BUSINESS, Some(before.id), after).await.unwrap();
    let shown: Vec<_> = saved
        .stages
        .iter()
        .map(|s| (s.name.as_str(), s.position, s.probability))
        .collect();
    assert_eq!(
        shown,
        [
            ("First", 0, 5),
            ("Caf\u{e9} \"meeting\"", 1, 35),
            ("Lost", 2, 0),
            ("Won", 3, 100)
        ]
    );
    let kept: Vec<_> = saved.stages[1..].iter().map(|s| s.id).collect();
    assert_eq!(kept, [ids[0], ids[3], ids[2]]);
    let borrowed = fields(vec![stage(Some(other.stages[0].id), "Taken", 1, "open")]);
    assert!(matches!(
        save(&pool, BUSINESS, Some(before.id), borrowed).await,
        Err(SalesError::MissingStage)
    ));
    let untouched = list(&pool, BUSINESS).await.unwrap();
    assert_eq!(untouched[0].stages, other.stages);
    assert_eq!(untouched[1].stages, saved.stages);
    clear().await
}

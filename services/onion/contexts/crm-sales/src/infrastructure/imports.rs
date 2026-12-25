use super::{
    digits, texts, validate_assignee, Chunk, ImportLeadRowResult, Lead, LeadImport, SalesError,
    UndoLeadImportResponse,
};
use crate::domain::phone;
use sqlx::{mysql::MySqlRow, MySqlConnection, MySqlPool, Row};
use std::collections::HashMap;

const SELECT:&str="SELECT *,CAST(UNIX_TIMESTAMP(created_at) AS SIGNED) started,CAST(UNIX_TIMESTAMP(completed_at) AS SIGNED) finished FROM crm_import_batches WHERE business_id=?";
fn record(r: MySqlRow) -> sqlx::Result<LeadImport> {
    Ok(LeadImport {
        id: r.try_get("id")?,
        created_by: r.try_get("created_by")?,
        file_name: r.try_get("file_name")?,
        total_rows: r.try_get("total_rows")?,
        created: r.try_get("created_count")?,
        updated: r.try_get("updated_count")?,
        skipped: r.try_get("skipped_count")?,
        failed: r.try_get("failed_count")?,
        status: r.try_get("status")?,
        created_at: r.try_get("started")?,
        completed_at: r.try_get("finished")?,
    })
}
async fn lock(c: &mut MySqlConnection, b: i64, id: i64) -> Result<LeadImport, SalesError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=? FOR UPDATE")))
        .bind(b)
        .bind(id)
        .fetch_optional(c)
        .await?
        .ok_or(SalesError::MissingImport)?;
    Ok(record(row)?)
}
pub async fn list(pool: &MySqlPool, b: i64) -> Result<Vec<LeadImport>, SalesError> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} ORDER BY created_at DESC,id DESC LIMIT 20"
    )))
    .bind(b)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(record).collect::<sqlx::Result<_>>()?)
}
pub async fn start(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    name: String,
    total: i32,
) -> Result<LeadImport, SalesError> {
    let mut tx = pool.begin().await?;
    let result=sqlx::query("INSERT INTO crm_import_batches(business_id,created_by,file_name,total_rows) VALUES(?,?,?,?)").bind(b).bind(actor).bind(name).bind(total).execute(&mut *tx).await?;
    let batch = lock(
        &mut tx,
        b,
        result
            .last_insert_id()
            .try_into()
            .map_err(|_| SalesError::Storage)?,
    )
    .await?;
    tx.commit().await?;
    Ok(batch)
}
pub async fn finish(pool: &MySqlPool, b: i64, id: i64) -> Result<LeadImport, SalesError> {
    let mut tx = pool.begin().await?;
    let mut batch = lock(&mut tx, b, id).await?;
    if batch.status == "running" {
        sqlx::query("UPDATE crm_import_batches SET status='completed',completed_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?").bind(b).bind(id).execute(&mut *tx).await?;
        batch = lock(&mut tx, b, id).await?;
    }
    tx.commit().await?;
    Ok(batch)
}
pub async fn undo(pool: &MySqlPool, b: i64, id: i64) -> Result<UndoLeadImportResponse, SalesError> {
    let mut tx = pool.begin().await?;
    if lock(&mut tx, b, id).await?.status == "undone" {
        return Err(SalesError::ImportClosed);
    }
    let removed=sqlx::query("DELETE FROM crm_leads WHERE business_id=? AND import_batch_id=? AND status='new' AND last_activity_at IS NULL AND next_follow_up IS NULL AND deal_id IS NULL").bind(b).bind(id).execute(&mut *tx).await?.rows_affected() as i64;
    let kept = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_leads WHERE business_id=? AND import_batch_id=?",
    )
    .bind(b)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE crm_import_batches SET status='undone',completed_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=?").bind(b).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(UndoLeadImportResponse { removed, kept })
}
#[derive(Default)]
struct Matcher {
    email: HashMap<String, i64>,
    /// Numbers and their leads by the digits all spellings end with.
    phone: HashMap<String, Vec<(String, i64)>>,
    company: HashMap<(String, String), i64>,
}
fn company(name: &str, first: &str, last: &str) -> (String, String) {
    (
        name.to_lowercase(),
        format!("{first} {last}").trim().to_lowercase(),
    )
}
impl Matcher {
    fn find(&self, l: &Lead) -> Option<i64> {
        self.email
            .get(&l.email)
            .copied()
            .or_else(|| {
                let known = self.phone.get(&phone::tail(&l.phone))?;
                phone::find(
                    &l.phone,
                    known.iter().map(|(phone, id)| (phone.as_str(), *id)),
                )
            })
            .or_else(|| {
                self.company
                    .get(&company(&l.company, &l.first, &l.last))
                    .copied()
            })
    }
    fn remember(&mut self, id: i64, l: &Lead) {
        if !l.email.is_empty() {
            self.email.insert(l.email.clone(), id);
        }
        if !l.phone.is_empty() {
            self.phone
                .entry(phone::tail(&l.phone))
                .or_default()
                .push((l.phone.clone(), id));
        }
        if !l.company.is_empty() {
            self.company
                .insert(company(&l.company, &l.first, &l.last), id);
        }
    }
    async fn load(c: &mut MySqlConnection, b: i64, rows: &[(i32, Lead)]) -> sqlx::Result<Self> {
        let mut m = Self::default();
        for (key, value) in [
            ("email", "email"),
            ("RIGHT(phone_digits,7)", "phone"),
            ("company_name", "company_name"),
        ] {
            let values = rows
                .iter()
                .map(|(_, l)| match value {
                    "email" => l.email.clone(),
                    "phone" => phone::tail(&l.phone),
                    _ => l.company.clone(),
                })
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>();
            if values.is_empty() {
                continue;
            }
            let mut q=sqlx::QueryBuilder::<sqlx::MySql>::new(format!("SELECT id,COALESCE({value},''),COALESCE(first_name,''),COALESCE(last_name,'') FROM crm_leads WHERE business_id="));
            q.push_bind(b).push(format!(" AND {key} IN ("));
            let mut args = q.separated(",");
            for v in values {
                args.push_bind(v);
            }
            for (id, found, first, last) in q
                .push(") ORDER BY id")
                .build_query_as::<(i64, String, String, String)>()
                .fetch_all(&mut *c)
                .await?
            {
                match value {
                    "email" => {
                        m.email.insert(found.to_lowercase(), id);
                    }
                    "phone" => m
                        .phone
                        .entry(phone::tail(&found))
                        .or_default()
                        .push((found, id)),
                    _ => {
                        m.company.insert(company(&found, &first, &last), id);
                    }
                }
            }
        }
        Ok(m)
    }
}
pub(super) async fn fill(c: &mut MySqlConnection, b: i64, id: i64, l: &Lead) -> sqlx::Result<()> {
    let phone = digits(&l.phone);
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new("UPDATE crm_leads SET ");
    for (col, v) in [
        ("first_name", &l.first),
        ("last_name", &l.last),
        ("job_title", &l.job_title),
        ("email", &l.email),
        ("phone", &l.phone),
        ("phone_digits", &phone),
        ("website", &l.website),
        ("linkedin", &l.linkedin),
        ("industry", &l.industry),
        ("size", &l.size),
        ("city", &l.city),
        ("country", &l.country),
        ("notes", &l.notes),
    ] {
        q.push(format!("{col}=COALESCE({col},"))
            .push_bind((!v.is_empty()).then_some(v))
            .push("),");
    }
    q.push("company_name=COALESCE(NULLIF(company_name,''),")
        .push_bind(&l.company)
        .push("),value=COALESCE(value,")
        .push_bind(l.value.map(onion_platform::money::format_cents))
        .push(") WHERE business_id=")
        .push_bind(b)
        .push(" AND id=")
        .push_bind(id)
        .build()
        .execute(c)
        .await?;
    Ok(())
}
/// Inserts leads in one statement and returns their IDs in the same order.
async fn insert(
    c: &mut MySqlConnection,
    b: i64,
    actor: i64,
    batch: i64,
    leads: &[Lead],
) -> Result<Vec<i64>, SalesError> {
    let Some(first) = leads.first() else {
        return Ok(Vec::new());
    };
    let mut q = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO crm_leads(import_batch_id,business_id,owner_id,",
    );
    for (column, _) in texts(first, &String::new()) {
        q.push(column).push(",");
    }
    q.push("company_name,source,status,assigned_to,value,billing) ");
    q.push_values(leads, |mut row, lead| {
        row.push_bind(batch).push_bind(b).push_bind(actor);
        for (_, value) in texts(lead, &digits(&lead.phone)) {
            row.push_bind((!value.is_empty()).then_some(value.clone()));
        }
        row.push_bind(&lead.company)
            .push_bind(&lead.source)
            .push_bind("new")
            .push_bind(lead.assigned)
            .push_bind(lead.value.map(onion_platform::money::format_cents))
            .push_bind(&lead.billing);
    });
    let first = q.build().execute(&mut *c).await?.last_insert_id();
    // The locked batch row keeps other requests from adding leads to it, so
    // these are exactly the rows above. IDs rise in insert order.
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM crm_leads WHERE business_id=? AND import_batch_id=? AND id>=? ORDER BY id",
    )
    .bind(b)
    .bind(batch)
    .bind(first)
    .fetch_all(c)
    .await?;
    if ids.len() != leads.len() {
        return Err(SalesError::Storage);
    }
    Ok(ids)
}
pub async fn rows(
    pool: &MySqlPool,
    b: i64,
    actor: i64,
    id: i64,
    chunk: Chunk,
) -> Result<Vec<ImportLeadRowResult>, SalesError> {
    let mut tx = pool.begin().await?;
    validate_assignee(&mut tx, b, chunk.assigned).await?;
    let mut valid = Vec::new();
    let mut results = Vec::new();
    let mut members = HashMap::new();
    for (row, mut lead) in chunk.rows {
        if lead.source.is_empty() {
            lead.source = chunk.source.clone()
        }
        if let Some(user) = lead.assigned.filter(|n| *n > 0) {
            let active = match members.get(&user) {
                Some(v) => *v,
                None => {
                    let active = match validate_assignee(&mut tx, b, Some(user)).await {
                        Ok(()) => true,
                        Err(SalesError::Invalid(_)) => false,
                        Err(e) => return Err(e),
                    };
                    members.insert(user, active);
                    active
                }
            };
            if !active {
                lead.assigned = chunk.assigned
            }
        } else {
            lead.assigned = chunk.assigned
        }
        match lead.normalize() {
            Ok(()) => valid.push((row, lead)),
            Err(error) => results.push(ImportLeadRowResult {
                row,
                outcome: "failed".into(),
                lead_id: None,
                error,
            }),
        }
    }
    if lock(&mut tx, b, id).await?.status != "running" {
        return Err(SalesError::ImportClosed);
    }
    let mut matcher = Matcher::load(&mut tx, b, &valid).await?;
    let failed = results.len() as i32;
    let (mut created, mut updated, mut skipped) = (0, 0, 0);
    // New leads are inserted together. Until then the matcher knows them by
    // their negative position, so later rows can still match them.
    let mut waiting = Vec::new();
    let mut inserted = Vec::new();
    let position = |id: i64| (id < 0).then(|| (-id - 1) as usize);
    for (row, l) in valid {
        let (lead_id, outcome) = if let Some(existing) = matcher.find(&l) {
            if chunk.fill {
                let existing = match position(existing) {
                    Some(new) => {
                        if new >= inserted.len() {
                            inserted.extend(insert(&mut tx, b, actor, id, &waiting).await?);
                            waiting.clear();
                        }
                        inserted[new]
                    }
                    None => existing,
                };
                fill(&mut tx, b, existing, &l).await?;
                updated += 1;
                (existing, "updated")
            } else {
                skipped += 1;
                (existing, "skipped")
            }
        } else {
            created += 1;
            let lead_id = -i64::from(created);
            matcher.remember(lead_id, &l);
            waiting.push(l);
            (lead_id, "created")
        };
        results.push(ImportLeadRowResult {
            row,
            outcome: outcome.into(),
            lead_id: Some(lead_id),
            error: String::new(),
        });
    }
    inserted.extend(insert(&mut tx, b, actor, id, &waiting).await?);
    for result in &mut results {
        if let Some(new) = result.lead_id.and_then(position) {
            result.lead_id = Some(inserted[new]);
        }
    }
    sqlx::query("UPDATE crm_import_batches SET created_count=created_count+?,updated_count=updated_count+?,skipped_count=skipped_count+?,failed_count=failed_count+? WHERE business_id=? AND id=?").bind(created).bind(updated).bind(skipped).bind(failed).bind(b).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(results)
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_imported_local_number_matches_its_international_spelling() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_205;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    for table in ["crm_leads", "crm_import_batches"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(BUSINESS)
        .execute(&pool)
        .await?;
    }
    let lead = |company: &str, phone: &str| Lead {
        company: company.into(),
        phone: phone.into(),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for phones in [
        vec!["+961 3 849 744"],
        vec!["03 849 744", "70 000 001", "+96170000001"],
    ] {
        let batch = start(&pool, BUSINESS, 1, "f.csv".into(), 3).await.unwrap();
        let chunk = Chunk {
            rows: phones
                .iter()
                .enumerate()
                .map(|(i, phone)| (i as i32, lead(&format!("{phone} Co"), phone)))
                .collect(),
            fill: false,
            assigned: None,
            source: "csv".into(),
        };
        let results = rows(&pool, BUSINESS, 1, batch.id, chunk).await.unwrap();
        seen.extend(results.into_iter().map(|r| r.lead_id.unwrap()));
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[2], seen[3]);
    assert_ne!(seen[1], seen[2]);
    Ok(())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn rows_repeated_in_one_request_share_the_new_lead() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_204;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || async {
        for table in ["crm_leads", "crm_import_batches"] {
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
    let lead = |company: &str, email: &str, city: &str| Lead {
        company: company.into(),
        email: email.into(),
        city: city.into(),
        ..Default::default()
    };
    let batch = start(&pool, BUSINESS, 1, "f.csv".into(), 6).await.unwrap();
    let chunk = Chunk {
        rows: vec![
            (1, lead("A", "a@example.invalid", "")),
            (2, lead("B", "b@example.invalid", "")),
            (3, lead("Other", "b@example.invalid", "Beirut")),
            (4, lead("C", "c@example.invalid", "")),
            (5, lead("Other", "a@example.invalid", "Tripoli")),
            (6, lead("Other", "c@example.invalid", "Saida")),
        ],
        fill: true,
        assigned: None,
        source: "csv".into(),
    };
    let results = rows(&pool, BUSINESS, 1, batch.id, chunk).await.unwrap();
    let ids: Vec<i64> = results.iter().map(|r| r.lead_id.unwrap()).collect();
    let (a, b, c) = (ids[0], ids[1], ids[3]);
    assert_eq!(ids, [a, b, b, c, a, c]);
    let outcomes: Vec<_> = results.iter().map(|r| r.outcome.as_str()).collect();
    assert_eq!(
        outcomes,
        ["created", "created", "updated", "created", "updated", "updated"]
    );
    let stored = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT id,company_name,city FROM crm_leads WHERE business_id=? ORDER BY id",
    )
    .bind(BUSINESS)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        stored,
        [
            (a, "A".into(), "Tripoli".into()),
            (b, "B".into(), "Beirut".into()),
            (c, "C".into(), "Saida".into())
        ]
    );
    clear().await
}

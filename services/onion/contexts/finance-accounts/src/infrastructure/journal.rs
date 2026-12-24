use super::Store;
use crate::{domain::Posting, journal::*};
use onion_platform::money::format_cents;
use sqlx::{MySql, QueryBuilder};
use std::collections::{BTreeSet, HashMap};

impl Store {
    pub async fn entries(
        &self,
        b: i64,
        id: Option<i64>,
        limit: i32,
        offset: i32,
    ) -> sqlx::Result<Vec<JournalEntry>> {
        let mut q=QueryBuilder::<MySql>::new("SELECT id,DATE_FORMAT(date,'%Y-%m-%d'),COALESCE(description,''),COALESCE(status,''),COALESCE(DATE_FORMAT(created_at,'%Y-%m-%dT%H:%i:%sZ'),'0001-01-01T00:00:00Z') FROM finance_journal_entries WHERE business_id=");
        q.push_bind(b);
        if let Some(id) = id {
            q.push(" AND id=").push_bind(id);
        }
        q.push(" ORDER BY date DESC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        let rows = q
            .build_query_as::<(i64, String, String, String, String)>()
            .fetch_all(&self.0)
            .await?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let mut q=QueryBuilder::<MySql>::new("SELECT l.entry_id,l.account_id,COALESCE(a.name,''),CAST(COALESCE(l.debit,0) AS DOUBLE),CAST(COALESCE(l.credit,0) AS DOUBLE) FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id LEFT JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id WHERE e.business_id=");
        q.push_bind(b).push(" AND l.entry_id IN (");
        let mut ids = q.separated(",");
        for row in &rows {
            ids.push_bind(row.0);
        }
        q.push(") ORDER BY l.id");
        let mut lines: HashMap<i64, Vec<JournalLine>> = HashMap::new();
        for (entry, account_id, account_name, debit, credit) in q
            .build_query_as::<(i64, i64, String, f64, f64)>()
            .fetch_all(&self.0)
            .await?
        {
            lines.entry(entry).or_default().push(JournalLine {
                account_id,
                account_name,
                debit,
                credit,
                ..Default::default()
            });
        }
        Ok(rows
            .into_iter()
            .map(|(id, date, description, status, created_at)| JournalEntry {
                id,
                date,
                description,
                status,
                created_at,
                lines: lines.remove(&id).unwrap_or_default(),
                ..Default::default()
            })
            .collect())
    }
    pub async fn draft(
        &self,
        b: i64,
        owner: i64,
        date: &str,
        description: &str,
        lines: &[Posting],
    ) -> sqlx::Result<i64> {
        let mut tx = self.0.begin().await?;
        let accounts = lines.iter().map(|l| l.account).collect::<BTreeSet<_>>();
        let mut q =
            QueryBuilder::<MySql>::new("SELECT id FROM finance_accounts WHERE business_id=");
        q.push_bind(b).push(" AND is_active=TRUE AND id IN (");
        let mut ids = q.separated(",");
        for id in &accounts {
            ids.push_bind(*id);
        }
        q.push(") ORDER BY id FOR UPDATE");
        if q.build().fetch_all(&mut *tx).await?.len() != accounts.len() {
            return Err(sqlx::Error::RowNotFound);
        }
        let entry=sqlx::query("INSERT INTO finance_journal_entries(owner_id,business_id,date,description,status) VALUES(?,?,?,?,'draft')").bind(owner).bind(b).bind(date).bind(description).execute(&mut *tx).await?.last_insert_id() as i64;
        for batch in lines.chunks(500) {
            QueryBuilder::<MySql>::new(
                "INSERT INTO finance_journal_lines(entry_id,account_id,debit,credit) ",
            )
            .push_values(batch, |mut row, l| {
                row.push_bind(entry)
                    .push_bind(l.account)
                    .push_bind(format_cents(l.debit))
                    .push_bind(format_cents(l.credit));
            })
            .build()
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(entry)
    }
}

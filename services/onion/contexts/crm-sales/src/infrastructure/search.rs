use super::{record, SalesError, LEADS};
use crate::domain::{
    digits,
    search::{Filter, STATUSES},
    timeline::Cursor,
    work::date,
};
use chrono::{DateTime, Datelike, NaiveTime};
use sqlx::{MySql, MySqlPool, QueryBuilder};
use voxie_contracts::contracts::crm::sales::v1::types::{
    GetLeadStatsResponse, LeadStatusCount, ListLeadsResponse,
};

pub fn patterns(raw: &str) -> (String, Option<String>) {
    let phone = digits(raw);
    // Without its leading zero, a local number is also found where it was
    // saved with a country code.
    let phone = match phone.trim_start_matches('0') {
        local if local.len() >= 7 => local.into(),
        _ => phone,
    };
    (
        onion_platform::search::pattern(raw),
        (phone.len() >= 3).then(|| format!("%{phone}%")),
    )
}
type Query<'a> = QueryBuilder<'a, MySql>;
fn reps(q: &mut Query<'_>, f: &Filter, calls: bool) {
    if f.reps.is_empty() {
        return;
    }
    q.push(if calls {
        " AND created_by IN (NULL"
    } else {
        " AND (assigned_to IN (NULL"
    });
    for &id in &f.reps {
        if id > 0 {
            q.push(",").push_bind(id);
        }
    }
    q.push(")");
    if !calls {
        if f.reps.contains(&0) {
            q.push(" OR assigned_to IS NULL");
        }
        q.push(")");
    }
}
fn set<'a>(q: &mut Query<'a>, column: &str, values: &'a [String]) {
    if values.is_empty() {
        return;
    }
    q.push(" AND ").push(column).push(" IN (");
    let mut args = q.separated(",");
    for v in values {
        args.push_bind(v);
    }
    q.push(")");
}
fn filter<'a>(q: &mut Query<'a>, f: &'a Filter) {
    let r = &f.input;
    reps(q, f, false);
    for (col, values) in ["source", "industry", "size", "country", "city", "billing"]
        .into_iter()
        .zip(&f.sets)
    {
        set(q, col, values)
    }
    if let Some(id) = r.import_id.filter(|v| *v > 0) {
        q.push(" AND import_batch_id=").push_bind(id);
    }
    match r.follow_up.as_str() {
        "none" => {
            q.push(" AND next_follow_up IS NULL");
        }
        "scheduled" => {
            q.push(" AND next_follow_up>='1000-01-01'");
        }
        "" => {}
        other => {
            let op = match other {
                "overdue" => "<",
                "today" => "=",
                "due" => "<=",
                _ => ">",
            };
            q.push(" AND next_follow_up").push(op).push_bind(f.today);
        }
    }
    for (col, p) in [
        ("phone_digits", &r.has_phone),
        ("email", &r.has_email),
        ("website", &r.has_website),
        ("linkedin", &r.has_linkedin),
        ("company_name", &r.has_company),
        ("value", &r.has_value),
    ] {
        if p.is_empty() {
            continue;
        }
        q.push(" AND COALESCE(")
            .push(col)
            .push(if col == "value" { ",0)" } else { ",'')" })
            .push(if p == "yes" { "<>" } else { "=" })
            .push(if col == "value" { "0" } else { "''" });
    }
    if r.contacted == "no" {
        q.push(" AND last_activity_at IS NULL");
    }
    if r.contacted == "yes" && f.bounds[2].is_none() {
        q.push(" AND last_activity_at>='1970-01-01 00:00:01'");
    }
    for (col, n) in [
        ("attempt_count>=", r.attempts_min),
        ("attempt_count<=", r.attempts_max),
    ] {
        if let Some(n) = n {
            q.push(" AND ").push(col).push_bind(n);
        }
    }
    for (col, n) in ["value>=", "value<="].into_iter().zip(&f.values) {
        if let Some(n) = n {
            q.push(" AND ").push(col).push_bind(n);
        }
    }
    for (col, d) in [
        "created_at>=",
        "created_at<",
        "last_activity_at>=",
        "last_activity_at<",
    ]
    .into_iter()
    .zip(f.bounds)
    {
        if let Some(d) = d {
            q.push(" AND ").push(col).push_bind(d);
        }
    }
    if !r.search.trim().is_empty() {
        let (pattern, phone) = patterns(&r.search);
        q.push(" AND (company_name LIKE ")
            .push_bind(pattern.clone())
            .push(" OR CONCAT_WS(' ',first_name,last_name) LIKE ")
            .push_bind(pattern.clone())
            .push(" OR email LIKE ")
            .push_bind(pattern.clone())
            .push(" OR job_title LIKE ")
            .push_bind(pattern)
            .push(" OR phone_digits LIKE ")
            .push_bind(phone)
            .push(")");
    }
}
pub async fn leads(pool: &MySqlPool, b: i64, f: Filter) -> Result<ListLeadsResponse, SalesError> {
    let r = &f.input;
    let sort = r.sort.as_str();
    let cursor = Cursor::decode(&r.cursor, sort)?;
    let (key, asc) = match sort {
        "follow_up" => ("COALESCE(next_follow_up,'9999-12-31')", true),
        "recent_activity" => ("COALESCE(last_activity_at,'1970-01-01 00:00:01')", false),
        "company" => ("company_name", true),
        _ => ("created_at", false),
    };
    let mut q = Query::new(LEADS.trim_end_matches('?'));
    q.push_bind(b);
    set(&mut q, "status", &f.statuses);
    filter(&mut q, &f);
    if let Some(c) = cursor {
        q.push(" AND (")
            .push(key)
            .push(if asc { ",id)>(" } else { ",id)<(" });
        match sort {
            "company" => {
                q.push_bind(c.v);
            }
            "follow_up" => {
                q.push_bind(
                    date(&c.v).ok_or_else(|| SalesError::Invalid("Invalid cursor".into()))?,
                );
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
        .push_bind(r.limit + 1);
    let mut count = Query::new("SELECT COUNT(*) FROM crm_leads WHERE business_id=");
    count.push_bind(b);
    set(&mut count, "status", &f.statuses);
    filter(&mut count, &f);
    let (mut rows, total) = tokio::try_join!(
        q.build().fetch_all(pool),
        count.build_query_scalar::<i64>().fetch_one(pool)
    )?;
    let more = rows.len() > r.limit as usize;
    rows.truncate(r.limit as usize);
    let leads = rows
        .into_iter()
        .map(record)
        .collect::<sqlx::Result<Vec<_>>>()?;
    let mut next_cursor = String::new();
    if let Some(last) = leads.last().filter(|_| more) {
        let v = match sort {
            "company" => last.company_name.clone(),
            "follow_up" => last
                .next_follow_up
                .clone()
                .unwrap_or_else(|| "9999-12-31".into()),
            _ => {
                let at = if sort == "recent_activity" {
                    last.last_activity_at.unwrap_or(1)
                } else {
                    last.created_at
                };
                DateTime::from_timestamp(at, 0)
                    .ok_or(SalesError::Storage)?
                    .format("%Y-%m-%dT%H:%M:%SZ")
                    .to_string()
            }
        };
        next_cursor = Cursor::encode(sort, v, last.id);
    }
    Ok(ListLeadsResponse {
        leads,
        next_cursor,
        total,
    })
}
pub async fn stats(
    pool: &MySqlPool,
    b: i64,
    f: Filter,
) -> Result<GetLeadStatsResponse, SalesError> {
    let start = f.today.and_time(NaiveTime::MIN) - f.offset;
    let month = f
        .today
        .with_day(1)
        .ok_or(SalesError::Storage)?
        .and_time(NaiveTime::MIN)
        - f.offset;
    let mut q = Query::new("SELECT status,COUNT(*),COUNT(IF(next_follow_up<");
    q.push_bind(f.today)
        .push(",1,NULL)),COUNT(IF(next_follow_up=")
        .push_bind(f.today)
        .push(",1,NULL)),COUNT(IF(converted_at>=")
        .push_bind(month)
        .push(",1,NULL)) FROM crm_leads WHERE business_id=")
        .push_bind(b);
    filter(&mut q, &f);
    let mut calls=Query::new("SELECT COUNT(*),COUNT(IF(outcome IN ('connected','callback','meeting_booked','not_interested'),1,NULL)) FROM crm_touchpoints WHERE business_id=");
    calls
        .push_bind(b)
        .push(" AND type='call' AND occurred_at>=")
        .push_bind(start);
    reps(&mut calls, &f, true);
    let (rows, (calls_today, connected_today)) = tokio::try_join!(
        q.push(" GROUP BY status")
            .build_query_as::<(String, i64, i64, i64, i64)>()
            .fetch_all(pool),
        calls.build_query_as::<(i64, i64)>().fetch_one(pool)
    )?;
    let mut out = GetLeadStatsResponse {
        calls_today,
        connected_today,
        ..Default::default()
    };
    for status in STATUSES {
        let mut count = 0;
        if let Some((_, n, overdue, today, converted)) = rows.iter().find(|row| row.0 == status) {
            count = *n;
            if !matches!(status, "qualified" | "disqualified") {
                out.follow_ups_overdue += overdue;
                out.follow_ups_today += today;
            }
            out.converted_this_month += converted;
        }
        out.by_status.push(LeadStatusCount {
            status: status.into(),
            count,
        });
    }
    Ok(out)
}

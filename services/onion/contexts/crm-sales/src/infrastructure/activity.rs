use super::{GetSalesActivityResponse, SalesError};
use chrono::{Duration, NaiveDate, NaiveTime};
use onion_platform::money::format_cents;
use sqlx::MySqlPool;
use std::collections::HashMap;
use voxie_contracts::contracts::crm::sales::v1::types::{RepActivity, SalesActivityDay};

pub async fn report(
    pool: &MySqlPool,
    b: i64,
    rep: Option<i64>,
    days: i32,
    (today, offset): (NaiveDate, Duration),
) -> Result<GetSalesActivityResponse, SalesError> {
    let first = today - Duration::days(i64::from(days) - 1);
    let since = first.and_time(NaiveTime::MIN) - offset;
    let mut daily = HashMap::<String, SalesActivityDay>::new();
    let mut reps = HashMap::<i64, (RepActivity, i64)>::new();
    let calls=sqlx::query_as::<_,(String,i64,i64,i64)>("SELECT DATE_FORMAT(DATE_ADD(occurred_at,INTERVAL CAST(? AS SIGNED) MINUTE),'%Y-%m-%d') local_day,created_by,COUNT(*),COUNT(IF(outcome IN ('connected','callback','meeting_booked','not_interested'),1,NULL)) FROM crm_touchpoints WHERE business_id=? AND type='call' AND occurred_at>=? AND (? IS NULL OR created_by=?) GROUP BY local_day,created_by")
        .bind(offset.num_minutes()).bind(b).bind(since).bind(rep).bind(rep).fetch_all(pool);
    let leads=sqlx::query_as::<_,(String,i64)>("SELECT DATE_FORMAT(DATE_ADD(created_at,INTERVAL CAST(? AS SIGNED) MINUTE),'%Y-%m-%d') local_day,COUNT(*) FROM crm_leads WHERE business_id=? AND created_at>=? AND (? IS NULL OR COALESCE(assigned_to,0)=?) GROUP BY local_day")
        .bind(offset.num_minutes()).bind(b).bind(since).bind(rep).bind(rep).fetch_all(pool);
    let qualified=sqlx::query_as::<_,(i64,i64)>("SELECT CAST(COALESCE(assigned_to,0) AS SIGNED) rep_id,COUNT(*) FROM crm_leads WHERE business_id=? AND converted_at>=? AND (? IS NULL OR COALESCE(assigned_to,0)=?) GROUP BY rep_id")
        .bind(b).bind(since).bind(rep).bind(rep).fetch_all(pool);
    let deals=sqlx::query_as::<_,(String,i64,i64,i64,i64)>("SELECT DATE_FORMAT(DATE_ADD(closed_at,INTERVAL CAST(? AS SIGNED) MINUTE),'%Y-%m-%d') local_day,CAST(COALESCE(assigned_to,0) AS SIGNED) rep_id,COUNT(IF(status='won',1,NULL)),COUNT(IF(status='lost',1,NULL)),CAST(SUM(IF(status='won',value*IF(billing='monthly',12,1)*100,0)) AS SIGNED) FROM crm_deals WHERE business_id=? AND status IN ('won','lost') AND closed_at>=? AND (? IS NULL OR COALESCE(assigned_to,0)=?) GROUP BY local_day,rep_id")
        .bind(offset.num_minutes()).bind(b).bind(since).bind(rep).bind(rep).fetch_all(pool);
    let (calls, leads, qualified, deals) = tokio::try_join!(calls, leads, qualified, deals)?;
    for (date, user, n, reached) in calls {
        let day = daily.entry(date).or_default();
        day.calls += n;
        day.reached += reached;
        let (share, _) = reps.entry(user).or_default();
        share.calls += n;
        share.reached += reached;
    }
    for (date, n) in leads {
        daily.entry(date).or_default().leads_added = n;
    }
    for (user, n) in qualified {
        reps.entry(user).or_default().0.leads_qualified = n;
    }
    for (date, user, won, lost, value) in deals {
        daily.entry(date).or_default().deals_won += won;
        let (share, amount) = reps.entry(user).or_default();
        share.deals_won += won;
        share.deals_lost += lost;
        *amount += value;
    }
    let mut out = GetSalesActivityResponse::default();
    for i in 0..days {
        let date = (first + Duration::days(i64::from(i))).to_string();
        let mut day = daily.remove(&date).unwrap_or_default();
        day.date = date;
        out.calls += day.calls;
        out.reached += day.reached;
        out.leads_added += day.leads_added;
        out.deals_won += day.deals_won;
        out.days.push(day);
    }
    let mut shares: Vec<_> = reps.into_iter().collect();
    use std::cmp::Reverse;
    shares.sort_by_key(|(id, (r, n))| (Reverse(r.calls), Reverse(r.deals_won), Reverse(*n), *id));
    let mut total = 0;
    for (id, (mut r, n)) in shares {
        r.rep_id = id;
        r.won_amount = format_cents(n);
        out.leads_qualified += r.leads_qualified;
        out.deals_lost += r.deals_lost;
        total += n;
        out.reps.push(r);
    }
    out.won_amount = format_cents(total);
    Ok(out)
}

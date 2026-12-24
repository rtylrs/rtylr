use super::{work::date, SalesError};
use chrono::{Duration, NaiveDate, NaiveDateTime, Utc};
use onion_platform::money::{format_cents, from_string};
use voxie_contracts::contracts::crm::sales::v1::types::ListLeadsRequest;

pub const STATUSES: [&str; 6] = [
    "new",
    "attempting",
    "connected",
    "nurture",
    "qualified",
    "disqualified",
];
pub struct Filter {
    pub input: ListLeadsRequest,
    pub reps: Vec<i64>,
    pub statuses: Vec<String>,
    pub sets: [Vec<String>; 6],
    pub values: [Option<String>; 2],
    pub bounds: [Option<NaiveDateTime>; 4],
    pub today: NaiveDate,
    pub offset: Duration,
}
pub fn day(raw: &str, minutes: i32) -> (NaiveDate, Duration) {
    let offset = Duration::minutes(if (-840..=840).contains(&minutes) {
        i64::from(minutes)
    } else {
        0
    });
    (
        date(raw).unwrap_or_else(|| (Utc::now() + offset).date_naive()),
        offset,
    )
}
pub fn split(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}
fn facet(raw: &str, key: &str) -> Result<Vec<String>, SalesError> {
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let list = serde_json::from_str::<Option<Vec<Option<String>>>>(raw)
        .map_err(|_| SalesError::Invalid(format!("{key} must be a JSON array of strings")))?;
    let mut values: Vec<_> = list
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .collect();
    values.sort();
    values.dedup();
    Ok(values)
}
impl Filter {
    pub fn parse(mut f: ListLeadsRequest) -> Result<Self, SalesError> {
        use SalesError::Invalid;
        let mut reps = split(&f.reps)
            .iter()
            .map(|v| {
                v.parse::<i64>()
                    .ok()
                    .filter(|v| *v >= 0)
                    .ok_or_else(|| Invalid("reps must be user ids".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        reps.sort_unstable();
        reps.dedup();
        let sets = [
            facet(&f.sources, "sources")?,
            facet(&f.industries, "industries")?,
            facet(&f.sizes, "sizes")?,
            facet(&f.countries, "countries")?,
            facet(&f.cities, "cities")?,
            split(&f.billing),
        ];
        let mut values = [None, None];
        let mut negative = false;
        for (i, (key, s)) in [("value_min", &f.value_min), ("value_max", &f.value_max)]
            .into_iter()
            .enumerate()
        {
            if !s.trim().is_empty() {
                let n = from_string(s.trim())
                    .ok_or_else(|| Invalid(format!("{key} must be a decimal amount")))?;
                negative |= n < 0;
                values[i] = Some(format_cents(n));
            }
        }
        let (today, offset) = day(&f.today, f.utc_offset_minutes);
        let mut bounds = [None; 4];
        for (i, (key, s)) in [
            ("created_from", &f.created_from),
            ("created_to", &f.created_to),
            ("active_from", &f.active_from),
            ("active_to", &f.active_to),
        ]
        .into_iter()
        .enumerate()
        {
            if !s.trim().is_empty() {
                let day = date(s.trim())
                    .ok_or_else(|| Invalid(format!("{key} must be a date (YYYY-MM-DD)")))?;
                bounds[i] = Some(
                    day.and_time(chrono::NaiveTime::MIN) + Duration::days((i % 2) as i64) - offset,
                );
            }
        }
        if f.sort.is_empty() {
            f.sort = "newest".into()
        }
        if !matches!(
            f.sort.as_str(),
            "newest" | "recent_activity" | "follow_up" | "company"
        ) {
            return Err(Invalid(format!("unknown sort {:?}", f.sort)));
        }
        let mut statuses = split(&f.statuses);
        if statuses.is_empty() {
            statuses = STATUSES.map(String::from).into()
        }
        for s in &statuses {
            if !STATUSES.contains(&s.as_str()) {
                return Err(Invalid(format!("unknown lead status {s:?}")));
            }
        }
        statuses.sort();
        statuses.dedup();
        for s in &sets[5] {
            if !matches!(s.as_str(), "one_time" | "monthly" | "yearly") {
                return Err(Invalid(format!("unknown billing {s:?}")));
            }
        }
        if !matches!(
            f.follow_up.as_str(),
            "" | "today" | "overdue" | "due" | "upcoming" | "scheduled" | "none"
        ) {
            return Err(Invalid(format!(
                "unknown follow-up window {:?}",
                f.follow_up
            )));
        }
        for p in [
            &f.has_phone,
            &f.has_email,
            &f.has_website,
            &f.has_linkedin,
            &f.has_company,
            &f.has_value,
            &f.contacted,
        ] {
            if !matches!(p.as_str(), "" | "yes" | "no") {
                return Err(Invalid(format!(
                    "presence filters are yes or no, not {p:?}"
                )));
            }
        }
        if [f.attempts_min, f.attempts_max]
            .into_iter()
            .flatten()
            .any(|n| n < 0)
        {
            return Err(Invalid("call attempts can't be negative".into()));
        }
        if negative {
            return Err(Invalid("value can't be negative".into()));
        }
        if reps.len() > 200 || sets[..5].iter().any(|s| s.len() > 200) {
            return Err(Invalid("pick at most 200 values per filter".into()));
        }
        f.search = f.search.chars().take(100).collect();
        f.limit = if f.limit <= 0 { 50 } else { f.limit.min(200) };
        Ok(Self {
            input: f,
            reps,
            statuses,
            sets,
            values,
            bounds,
            today,
            offset,
        })
    }
}

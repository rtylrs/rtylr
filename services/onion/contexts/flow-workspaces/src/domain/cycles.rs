use chrono::{Datelike, Days, NaiveDate, Utc, Weekday};
use onion_platform::dates::parse_date_strict;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const CYCLE_RANK_GAP: i64 = 1024;
pub const DEFAULT_CYCLE_LENGTH_DAYS: i64 = 14;
pub const MAX_CYCLE_DECISIONS: usize = 5000;
pub const CYCLE_MINUTES_PER_DAY: i64 = 8 * 60;

#[derive(Debug)]
pub enum Error {
    Denied,
    NotFound,
    ProjectNotFound,
    TaskNotFound,
    AlreadyActive,
    NotUpcoming,
    Completed,
    RankAnchor,
    InvalidMove,
    InvalidStatus,
    InvalidRequest,
    Conflict(&'static str),
    Undecided(usize),
    Decision { outdated: bool, reason: String },
    Storage,
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        eprintln!("Flow cycle storage error: {e}");
        Self::Storage
    }
}

pub fn dates(start: &str, end: &str) -> Result<(NaiveDate, NaiveDate), &'static str> {
    let start = match start {
        "" => Utc::now().date_naive(),
        _ => parse_date_strict(start).ok_or("Invalid start_date")?,
    };
    let end = match end {
        "" => start.checked_add_days(Days::new(DEFAULT_CYCLE_LENGTH_DAYS as u64)),
        _ => parse_date_strict(end),
    }
    .ok_or("Invalid end_date")?;
    if end < start {
        return Err("end_date cannot be before start_date");
    }
    Ok((start, end))
}

pub fn parse_optional_date(raw: &str, field: &str) -> Result<Option<NaiveDate>, String> {
    if raw.is_empty() {
        return Ok(None);
    }
    parse_date_strict(raw)
        .map(Some)
        .ok_or_else(|| format!("Invalid {field}"))
}

pub fn resolve_window(
    start_input: Option<NaiveDate>,
    end_input: Option<NaiveDate>,
    length_days: i64,
    stored_start: Option<NaiveDate>,
    stored_end: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), Error> {
    let start = start_input.unwrap_or(today);
    let end = match end_input {
        Some(end) => end,
        None => {
            let mut length = length_days;
            if length <= 0 {
                if let (Some(s), Some(e)) = (stored_start, stored_end) {
                    if e > s {
                        length = (e - s).num_days();
                    }
                }
            }
            if length <= 0 {
                length = DEFAULT_CYCLE_LENGTH_DAYS;
            }
            let days = u64::try_from(length).map_err(|_| Error::InvalidRequest)?;
            start
                .checked_add_days(Days::new(days))
                .ok_or(Error::InvalidRequest)?
        }
    };
    if end < start {
        return Err(Error::InvalidRequest);
    }
    Ok((start, end))
}

pub fn working_days_between(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    let mut days = Vec::new();
    let mut day = start;
    while day <= end {
        if !matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
            days.push(day);
        }
        let Some(next) = day.succ_opt() else {
            break;
        };
        day = next;
    }
    days
}

#[derive(Clone, Copy)]
pub struct RankedTask {
    pub task_id: i64,
    pub rank: i64,
    pub ranked: bool,
}

pub struct RankPlacement {
    pub rank: i64,
    pub renumber: Option<BTreeMap<i64, i64>>,
}

pub fn place_rank(
    list: &[RankedTask],
    moved_id: i64,
    before_id: i64,
    after_id: i64,
    at_top: bool,
) -> Result<RankPlacement, Error> {
    if before_id != 0 && after_id != 0 {
        return Err(Error::InvalidMove);
    }
    let anchor = before_id + after_id;
    let index = if anchor == 0 {
        if at_top {
            0
        } else {
            list.len()
        }
    } else {
        let Some(i) = list.iter().position(|item| item.task_id == anchor) else {
            return Err(Error::RankAnchor);
        };
        if after_id != 0 {
            i + 1
        } else {
            i
        }
    };
    let prev = index.checked_sub(1).and_then(|i| list.get(i));
    let next = list.get(index);
    let immediate = match (prev, next) {
        (None, None) => Some(CYCLE_RANK_GAP),
        (None, Some(next)) => {
            if next.ranked {
                Some(next.rank - CYCLE_RANK_GAP)
            } else {
                None
            }
        }
        (Some(prev), None) => {
            if prev.ranked {
                Some(prev.rank + CYCLE_RANK_GAP)
            } else {
                None
            }
        }
        (Some(prev), Some(next)) => {
            if prev.ranked && next.ranked && next.rank - prev.rank >= 2 {
                Some(prev.rank + (next.rank - prev.rank) / 2)
            } else {
                None
            }
        }
    };
    if let Some(rank) = immediate {
        return Ok(RankPlacement {
            rank,
            renumber: None,
        });
    }
    let mut renumber = BTreeMap::new();
    let mut position = 0i64;
    let mut assign = |id: i64| {
        position += 1;
        renumber.insert(id, position * CYCLE_RANK_GAP);
    };
    for (i, item) in list.iter().enumerate() {
        if i == index {
            assign(moved_id);
        }
        assign(item.task_id);
    }
    if index == list.len() {
        assign(moved_id);
    }
    let rank = renumber
        .get(&moved_id)
        .copied()
        .ok_or(Error::InvalidRequest)?;
    Ok(RankPlacement {
        rank,
        renumber: Some(renumber),
    })
}

pub struct StatusView<'a> {
    pub legacy: &'a str,
    pub id: Option<i64>,
    pub name: &'a str,
}

fn default_status_name(status: &str) -> &str {
    match status {
        "backlog" => "Backlog",
        "todo" => "To Do",
        "in_progress" => "In Progress",
        "in_review" => "In Review",
        "done" => "Done",
        "cancelled" => "Cancelled",
        other => other,
    }
}

fn shown_status_name(view: &StatusView<'_>) -> String {
    if view.name.is_empty() {
        default_status_name(view.legacy).to_owned()
    } else {
        view.name.to_owned()
    }
}

pub fn status_change(before: &StatusView<'_>, after: &StatusView<'_>) -> Option<(String, String)> {
    let from = shown_status_name(before);
    let to = shown_status_name(after);
    if before.id.unwrap_or(0) != after.id.unwrap_or(0) && from != to {
        return Some((from, to));
    }
    if before.legacy == after.legacy {
        return None;
    }
    Some((
        default_status_name(before.legacy).to_owned(),
        default_status_name(after.legacy).to_owned(),
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DecisionKind {
    Move,
    Backlog,
    Cancel,
}

#[derive(Clone)]
pub struct Decision {
    pub task_id: i64,
    pub decision: String,
    pub to_cycle_id: i64,
}

pub struct Planned {
    pub task_id: i64,
    pub kind: DecisionKind,
    pub to_cycle_id: i64,
}

pub struct CapacityLoad {
    pub user_id: i64,
    pub minutes: i64,
    pub task_count: i64,
}

pub struct CapacityData {
    pub project_id: Option<i64>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub project_members: Vec<i64>,
    pub loads: Vec<CapacityLoad>,
}

pub fn plan_completion(unfinished: &[i64], decisions: &[Decision]) -> Result<Vec<Planned>, Error> {
    if decisions.len() > MAX_CYCLE_DECISIONS {
        return Err(Error::Decision {
            outdated: false,
            reason: format!(
                "A cycle with more than {MAX_CYCLE_DECISIONS} unfinished tasks cannot be completed. Finish some or move them out first."
            ),
        });
    }
    let open = unfinished.iter().copied().collect::<HashSet<_>>();
    let mut chosen = HashMap::new();
    for decision in decisions {
        if !open.contains(&decision.task_id) {
            return Err(Error::Decision {
                outdated: true,
                reason: "the task is not an unfinished task of this cycle".into(),
            });
        }
        if chosen.contains_key(&decision.task_id) {
            return Err(Error::Decision {
                outdated: false,
                reason: "the task has more than one decision".into(),
            });
        }
        let (kind, to_cycle_id) = match decision.decision.as_str() {
            "backlog" => (DecisionKind::Backlog, 0),
            "cancel" => (DecisionKind::Cancel, 0),
            "move" => {
                if decision.to_cycle_id <= 0 {
                    return Err(Error::Decision {
                        outdated: false,
                        reason: "a move decision needs to_cycle_id".into(),
                    });
                }
                (DecisionKind::Move, decision.to_cycle_id)
            }
            _ => {
                return Err(Error::Decision {
                    outdated: false,
                    reason: "decision must be move, backlog or cancel".into(),
                })
            }
        };
        chosen.insert(decision.task_id, (kind, to_cycle_id));
    }
    let missing = unfinished.len().saturating_sub(chosen.len());
    if missing > 0 {
        return Err(Error::Undecided(missing));
    }
    let mut plan = Vec::with_capacity(unfinished.len());
    let mut backlog = Vec::new();
    for task_id in unfinished {
        let &(kind, to_cycle_id) = chosen.get(task_id).ok_or(Error::Undecided(missing))?;
        let item = Planned {
            task_id: *task_id,
            kind,
            to_cycle_id,
        };
        if kind == DecisionKind::Backlog {
            backlog.push(item);
        } else {
            plan.push(item);
        }
    }
    backlog.reverse();
    plan.extend(backlog);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_planning_rules_match_go() {
        assert_eq!(dates("2030-01-01", "").unwrap().1.to_string(), "2030-01-15");
        assert!(dates("2030-01-15", "2030-01-01").is_err());
        assert!(parse_optional_date("bad", "start_date").is_err());
        let today = NaiveDate::from_ymd_opt(2030, 1, 1).unwrap();
        let stored_start = Some(NaiveDate::from_ymd_opt(2030, 2, 1).unwrap());
        let stored_end = Some(NaiveDate::from_ymd_opt(2030, 2, 22).unwrap());
        assert_eq!(
            resolve_window(None, None, 0, stored_start, stored_end, today).unwrap(),
            (today, today.checked_add_days(Days::new(21)).unwrap())
        );
        assert!(matches!(
            resolve_window(
                Some(today),
                Some(today.checked_sub_days(Days::new(1)).unwrap()),
                0,
                None,
                None,
                today
            ),
            Err(Error::InvalidRequest)
        ));
        let days = working_days_between(
            NaiveDate::from_ymd_opt(2030, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2030, 1, 7).unwrap(),
        );
        assert_eq!(days.len(), 5);

        let mut list = vec![RankedTask {
            task_id: 1,
            rank: 1024,
            ranked: true,
        }];
        assert_eq!(place_rank(&list, 2, 0, 0, false).unwrap().rank, 2048);
        assert_eq!(place_rank(&list, 2, 0, 0, true).unwrap().rank, 0);
        list.push(RankedTask {
            task_id: 2,
            rank: 2048,
            ranked: true,
        });
        assert_eq!(place_rank(&list, 3, 2, 0, false).unwrap().rank, 1536);
        assert!(matches!(
            place_rank(&list, 3, 1, 2, false),
            Err(Error::InvalidMove)
        ));
        assert!(matches!(
            place_rank(&list, 3, 9, 0, false),
            Err(Error::RankAnchor)
        ));
        let unranked = vec![
            RankedTask {
                task_id: 1,
                rank: 0,
                ranked: false,
            },
            RankedTask {
                task_id: 2,
                rank: 0,
                ranked: false,
            },
        ];
        let placed = place_rank(&unranked, 3, 0, 0, false).unwrap();
        assert_eq!(placed.rank, 3072);
        assert_eq!(
            placed.renumber.unwrap(),
            BTreeMap::from([(1, 1024), (2, 2048), (3, 3072)])
        );

        let before = StatusView {
            legacy: "todo",
            id: None,
            name: "",
        };
        let after = StatusView {
            legacy: "done",
            id: None,
            name: "",
        };
        assert_eq!(
            status_change(&before, &after),
            Some(("To Do".into(), "Done".into()))
        );
        assert_eq!(
            status_change(
                &StatusView {
                    legacy: "todo",
                    id: Some(1),
                    name: "Backlog"
                },
                &StatusView {
                    legacy: "todo",
                    id: Some(1),
                    name: "Backlog"
                }
            ),
            None
        );

        let unfinished = vec![1, 2, 3, 4];
        let decisions = vec![
            Decision {
                task_id: 1,
                decision: "move".into(),
                to_cycle_id: 9,
            },
            Decision {
                task_id: 2,
                decision: "cancel".into(),
                to_cycle_id: 0,
            },
            Decision {
                task_id: 3,
                decision: "backlog".into(),
                to_cycle_id: 0,
            },
            Decision {
                task_id: 4,
                decision: "backlog".into(),
                to_cycle_id: 0,
            },
        ];
        let plan = plan_completion(&unfinished, &decisions).unwrap();
        assert_eq!(
            plan.iter().map(|p| p.task_id).collect::<Vec<_>>(),
            vec![1, 2, 4, 3]
        );
        assert!(matches!(
            plan_completion(&unfinished, &decisions[..3]),
            Err(Error::Undecided(1))
        ));
        assert!(matches!(
            plan_completion(&unfinished, &[decisions[1].clone(), decisions[1].clone()]),
            Err(Error::Decision {
                outdated: false,
                ..
            })
        ));
        assert!(matches!(
            plan_completion(
                &unfinished,
                &[Decision {
                    task_id: 99,
                    decision: "cancel".into(),
                    to_cycle_id: 0
                }]
            ),
            Err(Error::Decision { outdated: true, .. })
        ));
        assert!(matches!(
            plan_completion(
                &unfinished,
                &[Decision {
                    task_id: 1,
                    decision: "move".into(),
                    to_cycle_id: 0
                }]
            ),
            Err(Error::Decision {
                outdated: false,
                ..
            })
        ));
        let huge = (0..=MAX_CYCLE_DECISIONS)
            .map(|task_id| Decision {
                task_id: task_id as i64 + 1,
                decision: "cancel".into(),
                to_cycle_id: 0,
            })
            .collect::<Vec<_>>();
        assert!(matches!(
            plan_completion(&unfinished, &huge),
            Err(Error::Decision {
                outdated: false,
                ..
            })
        ));
    }
}

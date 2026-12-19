use super::{Caller, Workspaces};
use crate::domain::cycles::{working_days_between, Error, CYCLE_MINUTES_PER_DAY};
use chrono::NaiveDate;
use std::collections::{HashMap, HashSet};
use voxie_contracts::contracts::flow::cycle::v2::types::{
    CycleMemberCapacity, GetCycleCapacityResponse,
};

fn clamp(value: i64) -> i32 {
    value.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

fn zero_date(date: NaiveDate) -> bool {
    NaiveDate::from_ymd_opt(1, 1, 1) == Some(date)
}

impl Workspaces {
    pub async fn cycle_capacity(
        &self,
        c: Caller,
        id: i64,
    ) -> Result<GetCycleCapacityResponse, Error> {
        let data = self.store.capacity_data(c, id).await?;
        let mut order = Vec::new();
        let mut seen = HashSet::new();
        for user in &data.project_members {
            if *user > 0 && seen.insert(*user) {
                order.push(*user);
            }
        }
        let mut by_user = HashMap::new();
        let mut unassigned = (0i64, 0i64);
        for load in &data.loads {
            if load.user_id == 0 {
                unassigned = (load.minutes, load.task_count);
                continue;
            }
            by_user.insert(load.user_id, (load.minutes, load.task_count));
            if load.user_id > 0 && seen.insert(load.user_id) {
                order.push(load.user_id);
            }
        }
        let mut names = HashMap::new();
        for id in &order {
            let (name, _) = self
                .identity
                .member_contact(c.business, *id)
                .await
                .map_err(|_| Error::Storage)?
                .unwrap_or_default();
            if !name.is_empty() {
                names.insert(*id, name);
            }
        }
        let range = match (data.start_date, data.end_date) {
            (Some(start), Some(end)) if !zero_date(start) && !zero_date(end) => Some((start, end)),
            _ => None,
        };
        let working_days = range
            .map(|(start, end)| working_days_between(start, end))
            .unwrap_or_default();
        let mut leave_applied = false;
        let mut leave: HashMap<i64, HashSet<NaiveDate>> = HashMap::new();
        if let Some((start, end)) = range {
            if !order.is_empty() && !working_days.is_empty() {
                if let Ok(dates) = self
                    .store
                    .approved_leave_dates(c.business, &order, start, end)
                    .await
                {
                    leave = dates;
                    leave_applied = true;
                }
            }
        }
        let mut members = order
            .iter()
            .map(|&id| {
                let leave_days = working_days
                    .iter()
                    .filter(|day| leave.get(&id).is_some_and(|set| set.contains(*day)))
                    .count() as i64;
                let (committed, task_count) = by_user.get(&id).copied().unwrap_or((0, 0));
                let available = (working_days.len() as i64 - leave_days) * CYCLE_MINUTES_PER_DAY;
                (
                    committed,
                    CycleMemberCapacity {
                        user_id: id,
                        name: names.get(&id).cloned().unwrap_or_default(),
                        working_days: clamp(working_days.len() as i64),
                        leave_days: clamp(leave_days),
                        available_minutes: clamp(available),
                        committed_minutes: clamp(committed),
                        task_count: clamp(task_count),
                    },
                )
            })
            .collect::<Vec<_>>();
        members.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(GetCycleCapacityResponse {
            members: members.into_iter().map(|(_, member)| member).collect(),
            leave_applied,
            minutes_per_day: clamp(CYCLE_MINUTES_PER_DAY),
            unassigned_minutes: clamp(unassigned.0),
            unassigned_count: clamp(unassigned.1),
        })
    }
}

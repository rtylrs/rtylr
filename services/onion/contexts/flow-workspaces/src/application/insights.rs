use super::{Caller, Workspaces};
use crate::domain::{
    insights::{round1, MemberMinutes, ResolvedMember, Snapshot},
    Page,
};
use std::collections::HashMap;

impl Workspaces {
    async fn insight_members(
        &self,
        business: i64,
        candidates: Vec<MemberMinutes>,
        workspace: Option<i64>,
        project_ids: &[i64],
    ) -> Result<Vec<ResolvedMember>, String> {
        let mut minutes: HashMap<i64, i64> = HashMap::new();
        for member in candidates {
            if member.user_id <= 0 {
                return Err(format!(
                    "invalid Flow insights member id {}",
                    member.user_id
                ));
            }
            *minutes.entry(member.user_id).or_insert(0) += member.minutes;
        }
        for (user, value) in self
            .store
            .workday_minutes(business, workspace, project_ids)
            .await
            .map_err(|e| e.to_string())?
        {
            if user > 0 {
                *minutes.entry(user).or_insert(0) += value;
            }
        }
        let mut users = minutes.keys().copied().collect::<Vec<_>>();
        users.sort_by(|a, b| {
            let left = minutes.get(a).copied().unwrap_or(0);
            let right = minutes.get(b).copied().unwrap_or(0);
            if left == right {
                a.cmp(b)
            } else {
                right.cmp(&left)
            }
        });
        users.truncate(10);
        let mut people = self
            .store
            .contacts(business, users.iter().copied())
            .await
            .map_err(|e| e.to_string())?;
        let mut members = Vec::with_capacity(users.len());
        for user in users {
            let name = people
                .remove(&user)
                .map(|(name, _)| name)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("User {user}"));
            let value = minutes.get(&user).copied().unwrap_or(0);
            members.push(ResolvedMember {
                id: user.to_string(),
                name,
                hours: round1(value as f64 / 60.0),
            });
        }
        Ok(members)
    }
    pub async fn flow_insights_v1(
        &self,
        c: Caller,
        workspace: i64,
    ) -> Result<(Snapshot, Vec<ResolvedMember>), String> {
        let mut snapshot = self
            .store
            .insights_v1(workspace)
            .await
            .map_err(|e| e.to_string())?;
        let raw = std::mem::take(&mut snapshot.members);
        let members = self
            .insight_members(c.business, raw, Some(workspace), &[])
            .await?;
        Ok((snapshot, members))
    }
    pub async fn flow_insights_v2(
        &self,
        c: Caller,
    ) -> Result<(Snapshot, Vec<ResolvedMember>), String> {
        let follow_ups = self
            .store
            .follow_ups_project(c.business)
            .await
            .map_err(|e| e.to_string())?;
        let mut project_ids = Vec::new();
        let mut total = 0i64;
        let mut done = 0i64;
        for index in 1..=10i64 {
            let offset = (index - 1) * 200;
            if offset >= 2000 {
                break;
            }
            let (rows, count) = self
                .store
                .projects(
                    c,
                    Some(["".into(), "".into(), "".into()]),
                    &Page::new(index as i32, 200),
                )
                .await
                .map_err(|e| e.to_string())?;
            for project in &rows {
                project_ids.push(project.id);
                if Some(project.id) == follow_ups {
                    continue;
                }
                total += i64::from(project.task_count);
                done += i64::from(project.completed_count);
            }
            if rows.len() < 200 || offset + 200 >= count {
                break;
            }
        }
        let now = chrono::Utc::now().naive_utc();
        let mut snapshot = self
            .store
            .insights_v2(c.business, &project_ids, now, now.date())
            .await
            .map_err(|e| e.to_string())?;
        snapshot.total_tasks = total;
        snapshot.done_tasks = done;
        if project_ids.is_empty() {
            return Ok((snapshot, vec![]));
        }
        let raw = std::mem::take(&mut snapshot.members);
        let members = self
            .insight_members(c.business, raw, None, &project_ids)
            .await?;
        Ok((snapshot, members))
    }
}

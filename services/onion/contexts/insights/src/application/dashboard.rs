use crate::{
    domain::span::Span,
    infrastructure::{sales::missing_sources, Store},
};
use chrono::{DateTime, Datelike, Months, NaiveDateTime, NaiveTime, Utc};
use onion_flow_insights::infrastructure::Reader;
use voxie_contracts::contracts::insights::dashboard::v1::types::*;
pub fn windows(now: NaiveDateTime) -> [(NaiveDateTime, NaiveDateTime); 2] {
    let start = now.date().with_day(1).unwrap().and_time(NaiveTime::MIN);
    let prior = start - Months::new(1);
    [(start, now), (prior, prior + (now - start))]
}
pub fn metric(value: i64, prior: i64) -> Option<Box<InsightsMetricCard>> {
    Some(Box::new(InsightsMetricCard {
        value,
        delta_pct: if prior == 0 {
            0.
        } else {
            (value - prior) as f64 / prior as f64 * 100.
        },
    }))
}
fn project(p: onion_flow_insights::domain::DashboardProject) -> DashboardProject {
    DashboardProject {
        project_id: p.id,
        project_name: p.name,
        status: p.status,
        visibility: p.visibility,
    }
}
impl Store {
    pub async fn projects(&self, b: i64, user: i64) -> sqlx::Result<ListProjectsResponse> {
        let projects = Reader(&self.0)
            .projects(b, user)
            .await?
            .into_iter()
            .map(project)
            .collect();
        Ok(ListProjectsResponse { projects })
    }
    pub async fn project_dashboard(
        &self,
        b: i64,
        user: i64,
        id: i64,
        bypass: bool,
        finance: bool,
        now: NaiveDateTime,
    ) -> sqlx::Result<Option<GetProjectDashboardResponse>> {
        let flow = Reader(&self.0);
        let Some(found) = flow.project(b, user, id, bypass).await? else {
            return Ok(None);
        };
        let reports = onion_finance_reports::infrastructure::Store(self.0.clone());
        let (stats, (all_time_minutes, current, prior_minutes), totals) = tokio::try_join!(
            flow.progress(b, id),
            flow.project_time(b, id, windows(now)),
            async {
                Ok(if finance {
                    Some(
                        reports
                            .project_invoices(b, id, onion_platform::invoices::today(b))
                            .await?,
                    )
                } else {
                    None
                })
            },
        )?;
        let hours = ProjectHoursLogged {
            all_time_minutes,
            prior_minutes,
            this_month: metric(current, prior_minutes),
        };
        let progress = ProjectProgress {
            total_tasks: stats.total,
            completed_tasks: stats.done,
            percent: if stats.total > 0 {
                (stats.done as f64 / stats.total as f64 * 100.).min(100.)
            } else {
                0.
            },
        };
        let overdue_tasks = stats
            .tasks
            .into_iter()
            .map(|t| OverdueTask {
                task_id: t.id,
                title: t.title,
                due_date: t.due,
                assignee_id: t.assignee,
                assignee_name: t.assignee.and(t.name),
            })
            .collect();
        let invoices = totals.map(
            |(invoice_count, invoiced, paid, outstanding, overdue, overdue_count)| {
                Box::new(ProjectInvoices {
                    invoice_count,
                    invoiced,
                    paid,
                    outstanding,
                    overdue,
                    overdue_count,
                })
            },
        );
        Ok(Some(GetProjectDashboardResponse {
            project: Some(Box::new(project(found))),
            progress: Some(Box::new(progress)),
            hours: Some(Box::new(hours)),
            overdue_task_count: stats.overdue,
            overdue_tasks,
            invoices,
        }))
    }
    pub async fn summary(
        &self,
        b: i64,
        now: DateTime<Utc>,
    ) -> sqlx::Result<GetDashboardSummaryResponse> {
        let locale = self.locale(b).await?;
        let [month, previous] = Span::month_to_date(now, locale.tz);
        let ((r, o, c, e), (rp, op, cp, ep)) = tokio::try_join!(
            self.dashboard_totals(b, month, &locale),
            self.dashboard_totals(b, previous, &locale),
        )?;
        let missing_sources = missing_sources(&[&r, &rp]);
        let (r, rp) = (r.total(), rp.total());
        let margin = |revenue: i64, expense: i64| {
            if revenue > 0 {
                (revenue - expense) as f64 / revenue as f64 * 100.
            } else {
                0.
            }
        };
        let value = margin(r, e);
        let prior = margin(rp, ep);
        let delta_pct = if prior == 0. {
            0.
        } else {
            (value - prior) / prior * 100.
        };
        Ok(GetDashboardSummaryResponse {
            revenue: metric(r, rp),
            orders: metric(o, op),
            customers: metric(c, cp),
            margin: Some(Box::new(InsightsPctCard { value, delta_pct })),
            missing_sources,
        })
    }
    pub async fn sales(&self, b: i64, now: NaiveDateTime) -> sqlx::Result<GetSalesSummaryResponse> {
        let [(start, end), (a, z)] = windows(now);
        let sales = onion_crm_sales::infrastructure::SqlSales(self.0.clone());
        let (
            (open_deal_count, open_pipeline_value),
            (won, prior, recent_won_deal_count),
            (active_contract_count, mrr, previous),
        ) = tokio::try_join!(
            sales.pipeline_total(b),
            sales.won_windows(b, [(start, end), (a, z)]),
            sales.recurring_revenue(b, start, end),
        )?;
        Ok(GetSalesSummaryResponse {
            open_pipeline_value,
            open_deal_count,
            won: metric(won, prior),
            recent_won_deal_count,
            mrr: metric(mrr, previous),
            active_contract_count,
        })
    }
    pub async fn delivery(&self, b: i64) -> sqlx::Result<GetInsightsResponse> {
        let d = Reader(&self.0).delivery(b).await?;
        Ok(GetInsightsResponse {
            total_tasks: d.total,
            completed_tasks: d.completed,
            in_progress_tasks: d.active,
            overdue_tasks: d.overdue,
            avg_cycle_time_days: d.cycle_days,
            velocity: d.this_week,
            velocity_change: d.this_week - d.last_week,
        })
    }
    pub async fn workload(&self, b: i64) -> sqlx::Result<GetWorkloadResponse> {
        let workload = Reader(&self.0)
            .workload(b)
            .await?
            .into_iter()
            .map(|m| WorkloadEntry {
                user_id: m.user_id,
                open_tasks: (m.total - m.completed - m.active).max(0),
                in_progress_tasks: m.active,
                completed_tasks: m.completed,
                overdue_tasks: m.overdue,
                total_active: (m.total - m.completed).max(0),
            })
            .collect();
        Ok(GetWorkloadResponse { workload })
    }
    pub async fn roadmap(&self, b: i64) -> sqlx::Result<GetRoadmapResponse> {
        let projects = Reader(&self.0)
            .public_roadmap(b)
            .await?
            .into_iter()
            .map(|p| RoadmapProject {
                progress_percent: p.progress(),
                project_id: p.id,
                project_name: p.name,
                status: p.status,
                total_tasks: p.total,
                completed_tasks: p.done,
                start_date: p.start,
                due_date: p.due,
            })
            .collect();
        Ok(GetRoadmapResponse { projects })
    }
    pub async fn hours(&self, b: i64, now: NaiveDateTime) -> sqlx::Result<GetHoursSummaryResponse> {
        let [(start, end), (a, z)] = windows(now);
        let flow = Reader(&self.0);
        let current = flow.logged(b, [(start, end), (a, z)]).await?;
        let prior_minutes = current.iter().map(|v| v.prior_minutes).sum();
        let logged = metric(current.iter().map(|v| v.minutes).sum(), prior_minutes);
        let projects = current
            .into_iter()
            .filter(|v| v.public && v.minutes > 0)
            .map(|v| ProjectHours {
                project_id: v.project_id,
                project_name: v.name,
                minutes: v.minutes,
            })
            .collect();
        Ok(GetHoursSummaryResponse {
            logged,
            prior_minutes,
            projects,
        })
    }
}

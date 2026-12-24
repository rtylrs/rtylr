pub struct DashboardProject {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub visibility: String,
}
pub struct LateTask {
    pub id: i64,
    pub title: String,
    pub due: String,
    pub assignee: Option<i64>,
    pub name: Option<String>,
}
pub struct Progress {
    pub total: i64,
    pub done: i64,
    pub overdue: i64,
    pub tasks: Vec<LateTask>,
}
pub struct Delivery {
    pub total: i64,
    pub completed: i64,
    pub overdue: i64,
    pub active: i64,
    pub cycle_days: f64,
    pub this_week: i64,
    pub last_week: i64,
}
pub struct Workload {
    pub user_id: i64,
    pub total: i64,
    pub completed: i64,
    pub active: i64,
    pub overdue: i64,
}
pub struct Project {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub start: String,
    pub due: String,
    pub total: i64,
    pub done: i64,
}
impl Project {
    pub fn progress(&self) -> f64 {
        if self.total == 0 {
            0.
        } else {
            self.done as f64 / self.total as f64 * 100.
        }
    }
}
pub struct Logged {
    pub project_id: i64,
    pub name: String,
    pub public: bool,
    pub minutes: i64,
    pub prior_minutes: i64,
}

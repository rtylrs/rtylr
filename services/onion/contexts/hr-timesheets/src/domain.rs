#[derive(Debug, Clone, Default)]
pub struct TimesheetEntry {
    pub staff_id: i64,
    pub staff_name: String,
    pub week_start: String,
    pub total_hours: f64,
    pub regular_hours: f64,
    pub overtime_hours: f64,
}
pub struct ProjectCost {
    pub cents: i64,
    pub costed_minutes: i64,
    pub uncosted_minutes: i64,
    pub uncosted_employees: i64,
}

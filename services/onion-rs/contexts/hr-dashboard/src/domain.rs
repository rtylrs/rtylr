use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct DashboardStats {
    pub total_staff: i64,
    pub on_shift_today: i64,
    pub pending_time_off: i64,
    pub payroll_draft: i64,
}

#[derive(Debug, Clone, Default)]
pub struct DashboardWidget {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub role_id: i64,
    pub widget_type: String,
    pub position_x: i32,
    pub position_y: i32,
    pub width: i32,
    pub height: i32,
    pub config: Vec<u8>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct DashboardWidgetInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub role_id: i64,
    pub widget_type: String,
    pub position_x: i32,
    pub position_y: i32,
    pub width: i32,
    pub height: i32,
    pub config: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct CalendarDay {
    pub date: String,
    pub appointments: Vec<CalendarAppointment>,
}

#[derive(Debug, Clone, Default)]
pub struct CalendarAppointment {
    pub id: i64,
    pub business_id: i64,
    pub service_id: i64,
    pub customer_name: String,
    pub start_time: String,
    pub end_time: String,
    pub status: String,
}

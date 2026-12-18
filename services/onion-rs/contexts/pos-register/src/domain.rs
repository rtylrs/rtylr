use chrono::NaiveDate;
pub struct Page {
    pub business: i64,
    pub location: i64,
    pub party: i64,
    pub limit: i64,
    pub offset: i64,
}
impl Page {
    pub fn trim<T>(&self, items: &mut Vec<T>) -> bool {
        let more = items.len() > self.limit as usize;
        items.truncate(self.limit as usize);
        more
    }
}
pub fn overdue(status: &str, due: NaiveDate, today: NaiveDate) -> bool {
    status == "overdue" || due < today
}
pub fn pattern(query: &str) -> String {
    format!(
        "%{}%",
        query
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn today_is_not_late_unless_marked_overdue() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert!(!overdue("sent", today, today));
        assert!(overdue("overdue", today, today));
        assert!(overdue("pending", today.pred_opt().unwrap(), today));
        assert_eq!(pattern(" 10%_A\\B "), r"%10\%\_A\\B%");
    }
}

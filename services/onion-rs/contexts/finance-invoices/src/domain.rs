pub struct Page {
    pub number: i64,
    pub size: i64,
    pub limit: i64,
    pub offset: i64,
}
impl Page {
    pub fn new(number: i64, size: i64) -> Self {
        let number = number.max(1);
        let size = if size < 1 { 50 } else { size };
        let limit = size.min(500);
        Self {
            number,
            size,
            limit,
            offset: (number - 1).saturating_mul(limit).min(10000),
        }
    }
    pub fn trim<T>(&self, rows: &mut Vec<T>) -> bool {
        let more = rows.len() > self.limit as usize;
        rows.truncate(self.limit as usize);
        more
    }
}

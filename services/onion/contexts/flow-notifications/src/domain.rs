use chrono::NaiveDateTime;

pub struct Notice {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub description: String,
    pub task_id: Option<i64>,
    pub task_title: String,
    pub actor_id: Option<i64>,
    pub actor_name: String,
    pub project: String,
    pub project_color: String,
    pub read: bool,
    pub created: Option<NaiveDateTime>,
}

impl Notice {
    pub fn initials(&self) -> String {
        self.actor_name
            .split([' ', '\t'])
            .filter_map(|part| part.chars().next())
            .take(2)
            .map(|c| c.to_ascii_uppercase())
            .collect()
    }
}

pub struct Page {
    pub number: i32,
    pub limit: i32,
}

impl Page {
    pub fn new(number: i32, limit: i32) -> Self {
        Self {
            number: number.max(1),
            limit: if limit <= 0 { 50 } else { limit.min(500) },
        }
    }
    pub fn offset(&self) -> i64 {
        i64::from(self.number - 1) * i64::from(self.limit)
    }
}

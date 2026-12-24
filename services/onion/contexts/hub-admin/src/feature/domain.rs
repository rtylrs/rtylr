use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct Flag {
    pub key: String,
    pub description: String,
    pub enabled: bool,
    pub rollout_percentage: i32,
    pub variant_on: String,
    pub variant_off: String,
}

#[derive(Debug, Clone, Default)]
pub struct Target {
    pub feature_key: String,
    pub owner_id: i64,
    pub enabled: bool,
    pub variant: String,
}

#[derive(Debug, Clone, Default)]
pub struct Condition {
    pub attribute: String,
    pub operator: String,
    pub value: String,
}

#[derive(Debug, Clone, Default)]
pub struct Rule {
    pub id: i64,
    pub feature_key: String,
    pub priority: i32,
    pub description: String,
    pub variant: String,
    pub rollout_percentage: i32,
    pub enabled: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, Default)]
pub struct Resolution {
    pub key: String,
    pub enabled: bool,
    pub variant: String,
}

#[derive(Debug, Clone, Default)]
pub struct EvalContext {
    pub user_id: i64,
    pub anonymous_id: String,
    pub attributes: HashMap<String, String>,
}

impl EvalContext {
    pub fn subject_id(&self) -> String {
        if self.user_id != 0 {
            self.user_id.to_string()
        } else {
            self.anonymous_id.clone()
        }
    }
}

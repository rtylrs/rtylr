use serde_json::{json, Value};
#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct Definition {
    pub name: String,
    pub trigger_type: String,
    #[serde(default = "empty_config")]
    pub trigger_config: Value,
    pub actions: Value,
    pub is_active: bool,
}
fn empty_config() -> Value {
    json!({})
}
#[derive(serde::Serialize)]
pub struct Automation {
    pub id: i64,
    pub owner_id: i64,
    pub name: String,
    pub trigger_type: String,
    pub trigger_config: Value,
    pub actions: Value,
    pub is_active: bool,
    pub last_run_at: Option<String>,
    pub run_count: i64,
    pub created_at: String,
    pub updated_at: String,
}
impl Definition {
    pub fn normalize(&mut self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err("Automation name is required".into());
        }
        match self.trigger_type.as_str() {
            "" => return Err("Trigger type is required".into()),
            "order_created" | "customer_signup" | "loyalty_tier_up" | "loyalty_tier_down"
            | "date_birthday" | "inactivity" | "tag_added" | "points_threshold" => {}
            other => return Err(format!("trigger_type {other:?} is unsupported")),
        }
        self.normalize_actions()
    }
    pub fn normalize_actions(&mut self) -> Result<(), String> {
        if self.actions.is_null() {
            self.actions = json!([])
        }
        let Value::Array(actions) = &mut self.actions else {
            let kind = match &self.actions {
                Value::Bool(_) => "bool",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                _ => "object",
            };
            return Err(format!("actions must be a JSON array: json: cannot unmarshal {kind} into Go value of type []json.RawMessage"));
        };
        for (i, action) in actions.iter_mut().enumerate() {
            if action.is_string() {
                *action = json!({"type":action.take()})
            }
            if !action.is_object() {
                return Err(format!(
                    "actions[{i}] must be an object with a canonical type"
                ));
            }
            if !matches!(
                action["type"].as_str(),
                Some("send_email" | "send_sms" | "award_points" | "tag_add")
            ) {
                return Err(format!("actions[{i}].type is unsupported"));
            }
        }
        Ok(())
    }
}
#[test]
fn actions_preserve_parameters_and_report_invalid_indices() {
    let mut f:Definition=serde_json::from_value(json!({"name":"Welcome","trigger_type":"customer_signup","actions":["tag_add",{"type":"award_points","points":5}]})).unwrap();
    f.normalize().unwrap();
    assert_eq!(f.trigger_config, json!({}));
    assert_eq!(
        f.actions,
        json!([{"type":"tag_add"},{"type":"award_points","points":5}])
    );
    f.actions[1]["type"] = json!("unknown");
    assert_eq!(f.normalize().unwrap_err(), "actions[1].type is unsupported");
}

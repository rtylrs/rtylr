use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KdsError {
    ItemNotFound,
    Other(String),
}

impl From<String> for KdsError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct KdsOrder {
    pub id: i64,
    pub order_number: String,
    pub order_type: String,
    pub status: String,
    pub table_id: i64,
    pub customer_name: String,
    pub kitchen_notes: String,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub owner_id: i64,
    pub business_id: i64,
    pub items: Vec<KdsItem>,
}

#[derive(Debug, Clone, Default)]
pub struct KdsItem {
    pub id: i64,
    pub order_id: i64,
    pub name: String,
    pub quantity: f64,
    pub notes: String,
    pub status: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateItemStatusInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub order_id: i64,
    pub item_id: i64,
    pub status: String,
}

pub fn normalize_item_status(status: &str) -> Result<String, String> {
    match status.trim().to_lowercase().as_str() {
        "cooking" => Ok("preparing".to_string()),
        "new" => Ok("pending".to_string()),
        value @ ("pending" | "preparing" | "ready" | "served" | "cancelled") => {
            Ok(value.to_string())
        }
        _ => Err(format!("invalid status \"{status}\"")),
    }
}

pub fn derive_order_status_from_item_statuses(item_statuses: &[String]) -> String {
    if item_statuses.is_empty() {
        return "confirmed".to_string();
    }
    let mut all_served = true;
    let mut all_ready_or_served = true;
    let mut any_preparing_or_ready = false;
    for status in item_statuses {
        let Ok(norm) = normalize_item_status(status) else {
            continue;
        };
        if norm == "cancelled" {
            continue;
        }
        if norm != "served" {
            all_served = false;
        }
        if norm != "ready" && norm != "served" {
            all_ready_or_served = false;
        }
        if norm == "preparing" || norm == "ready" {
            any_preparing_or_ready = true;
        }
    }
    if all_served {
        "served".to_string()
    } else if all_ready_or_served {
        "ready".to_string()
    } else if any_preparing_or_ready {
        "preparing".to_string()
    } else {
        "confirmed".to_string()
    }
}

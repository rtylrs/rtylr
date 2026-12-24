use chrono::NaiveDateTime;

pub const WAREHOUSE_NOT_FOUND: &str = "warehouse not found";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarehouseStatus {
    Active,
    Inactive,
}

impl WarehouseStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Warehouse {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub manager_name: String,
    pub capacity: i64,
    pub is_default: bool,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Warehouse {
    pub fn has_location(&self) -> bool {
        !self.city.trim().is_empty() || !self.country.trim().is_empty()
    }

    pub fn has_manager(&self) -> bool {
        !self.manager_name.trim().is_empty()
    }

    pub fn has_capacity(&self) -> bool {
        self.capacity > 0
    }

    pub fn display_name(&self) -> String {
        self.name.trim().to_string()
    }

    pub fn status(&self) -> WarehouseStatus {
        if self.is_active {
            WarehouseStatus::Active
        } else {
            WarehouseStatus::Inactive
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WarehouseInput {
    pub name: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub manager_name: String,
    pub capacity: i64,
    pub is_default: bool,
    pub is_active: bool,
}

impl WarehouseInput {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err("warehouse name is required".to_string());
        }
        if self.capacity < 0 {
            return Err("warehouse capacity must not be negative".to_string());
        }
        Ok(())
    }
}

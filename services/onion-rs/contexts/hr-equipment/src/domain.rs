use chrono::{NaiveDate, NaiveDateTime};

pub const EQUIPMENT_STATUS_PENDING: &str = "pending";
pub const EQUIPMENT_STATUS_APPROVED: &str = "approved";
pub const EQUIPMENT_STATUS_REJECTED: &str = "rejected";
pub const EQUIPMENT_STATUS_FULFILLED: &str = "fulfilled";

pub const ASSET_STATUS_AVAILABLE: &str = "available";
pub const ASSET_STATUS_ASSIGNED: &str = "assigned";
pub const ASSET_STATUS_RETIRED: &str = "retired";
pub const ASSET_STATUS_REPAIR: &str = "repair";

pub const ASSET_CONDITION_NEW: &str = "new";
pub const ASSET_CONDITION_GOOD: &str = "good";
pub const ASSET_CONDITION_FAIR: &str = "fair";
pub const ASSET_CONDITION_DAMAGED: &str = "damaged";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EquipmentError {
    EmployeeNotFound,
    AccessDenied,
    ApproverNotAllowed,
    SelfApproval,
    RequestNotPending,
    InvalidNeededByDate,
    EmptyItemName,
    NonPositiveQuantity,
    RequestNotFound,
    AssetNotFound,
    AssetAlreadyAssigned,
    ApprovalChainNotConfigured,
    InvalidAssetCondition,
    Other(String),
}

impl From<String> for EquipmentError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub fn is_valid_equipment_status(status: &str) -> bool {
    matches!(
        status,
        EQUIPMENT_STATUS_PENDING
            | EQUIPMENT_STATUS_APPROVED
            | EQUIPMENT_STATUS_REJECTED
            | EQUIPMENT_STATUS_FULFILLED
    )
}

pub fn is_valid_asset_status(status: &str) -> bool {
    matches!(
        status,
        ASSET_STATUS_AVAILABLE | ASSET_STATUS_ASSIGNED | ASSET_STATUS_RETIRED | ASSET_STATUS_REPAIR
    )
}

pub fn is_valid_asset_condition(condition: &str) -> bool {
    matches!(
        condition,
        ASSET_CONDITION_NEW | ASSET_CONDITION_GOOD | ASSET_CONDITION_FAIR | ASSET_CONDITION_DAMAGED
    )
}

#[derive(Debug, Clone, Default)]
pub struct EquipmentRequestRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub item_name: String,
    pub quantity: i32,
    pub reason: String,
    pub status: String,
    pub current_approval_level: i32,
    pub approved_by: i64,
    pub rejection_reason: String,
    pub needed_by_date: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AssetRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub category: String,
    pub serial_number: String,
    pub location_id: i64,
    pub assigned_to: i64,
    pub status: String,
    pub condition: String,
    pub purchase_date: String,
    pub purchase_price_minor_units: i64,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ListEquipmentRequestsParams {
    pub employee_id: i64,
    pub status: String,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct CreateEquipmentRequestParams {
    pub employee_id: i64,
    pub item_name: String,
    pub quantity: i32,
    pub reason: String,
    pub needed_by_date: String,
}

#[derive(Debug, Clone, Default)]
pub struct CreateAssetParams {
    pub name: String,
    pub category: String,
    pub serial_number: String,
    pub location_id: i64,
    pub condition: String,
    pub purchase_date: String,
    pub purchase_price_minor_units: i64,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct ListAssetsParams {
    pub location_id: Option<i64>,
    pub status: Option<String>,
    pub condition: Option<String>,
    pub assigned_to: Option<i64>,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalChainInfo {
    pub total_levels: i32,
    pub levels: Vec<ApprovalLevelInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalLevelInfo {
    pub level_order: i32,
    pub approver_type: String,
    pub approver_role_id: i64,
    pub approver_employee_id: i64,
}

pub fn parse_date_strict(value: &str) -> Option<NaiveDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

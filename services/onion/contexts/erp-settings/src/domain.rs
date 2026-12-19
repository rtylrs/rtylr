use chrono::NaiveDateTime;

pub const DEFAULT_CURRENCY: &str = "USD";
pub const DEFAULT_TAX_RATE: f64 = 8.25;
pub const DEFAULT_LOW_STOCK_THRESHOLD: f64 = 10.0;
pub const DEFAULT_WAREHOUSE_ID: i64 = 1;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub id: i64,
    pub business_id: i64,
    pub currency: String,
    pub tax_rate: f64,
    pub low_stock_threshold: f64,
    pub default_warehouse_id: i64,
    pub notify_on_low_stock: bool,
    pub notify_on_expiry: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsInput {
    pub business_id: i64,
    pub currency: String,
    pub tax_rate: f64,
    pub low_stock_threshold: f64,
    pub default_warehouse_id: i64,
    pub notify_on_low_stock: bool,
    pub notify_on_expiry: bool,
}

impl Settings {
    pub fn default_for(business_id: i64) -> Self {
        let now = chrono::Utc::now().naive_utc();
        Self {
            business_id,
            currency: DEFAULT_CURRENCY.to_string(),
            tax_rate: DEFAULT_TAX_RATE,
            low_stock_threshold: DEFAULT_LOW_STOCK_THRESHOLD,
            default_warehouse_id: DEFAULT_WAREHOUSE_ID,
            notify_on_low_stock: true,
            notify_on_expiry: true,
            created_at: Some(now),
            updated_at: Some(now),
            ..Default::default()
        }
    }
}

pub fn validate_input(input: &SettingsInput) -> Result<(), &'static str> {
    if input.business_id <= 0 {
        return Err("business_id must be greater than 0");
    }
    if input.currency.is_empty() {
        return Err("currency is required");
    }
    if input.tax_rate < 0.0 {
        return Err("tax_rate must be greater than or equal to 0");
    }
    if input.tax_rate > 100.0 {
        return Err("tax_rate must be less than or equal to 100");
    }
    if input.low_stock_threshold < 0.0 {
        return Err("low_stock_threshold must be greater than or equal to 0");
    }
    if input.default_warehouse_id <= 0 {
        return Err("default_warehouse_id must be greater than 0");
    }
    Ok(())
}

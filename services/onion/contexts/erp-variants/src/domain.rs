use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariantError {
    NotFound,
    ProductNotFound,
    Other(String),
}

impl From<String> for VariantError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for VariantError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "variant not found"),
            Self::ProductNotFound => write!(formatter, "product not found in business"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for VariantError {}

#[derive(Debug, Clone, Default)]
pub struct Variant {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    pub cost_price: f64,
    pub sale_price: f64,
    pub stock_quantity: f64,
    pub attributes: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct VariantInput {
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    pub cost_price: f64,
    pub sale_price: f64,
    pub stock_quantity: f64,
    pub attributes: String,
    pub is_active: bool,
}

/// An edit: a field that is `None` keeps its value.
#[derive(Debug, Clone, Default)]
pub struct VariantChange {
    pub product_id: Option<i64>,
    pub name: Option<String>,
    pub sku: Option<String>,
    pub barcode: Option<String>,
    pub cost_price: Option<f64>,
    pub sale_price: Option<f64>,
    pub stock_quantity: Option<f64>,
    pub attributes: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantStatus {
    Active,
    Inactive,
}

impl VariantStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }
}

impl std::fmt::Display for VariantStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Variant {
    pub fn margin(&self) -> f64 {
        if self.sale_price == 0.0 {
            return 0.0;
        }
        (self.sale_price - self.cost_price) / self.sale_price * 100.0
    }

    pub fn gross_profit(&self) -> f64 {
        self.sale_price - self.cost_price
    }

    pub fn stock_value(&self) -> f64 {
        self.stock_quantity * self.cost_price
    }

    pub fn status(&self) -> VariantStatus {
        if self.is_active {
            VariantStatus::Active
        } else {
            VariantStatus::Inactive
        }
    }
}

impl VariantInput {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.name.is_empty() {
            return Err("variant name is required");
        }
        if self.product_id <= 0 {
            return Err("variant must be linked to a valid product");
        }
        if self.sale_price < 0.0 {
            return Err("sale price must not be negative");
        }
        if self.cost_price < 0.0 {
            return Err("cost price must not be negative");
        }
        if self.stock_quantity < 0.0 {
            return Err("stock quantity must not be negative");
        }
        Ok(())
    }
}

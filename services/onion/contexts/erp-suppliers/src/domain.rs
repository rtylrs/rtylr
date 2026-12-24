use chrono::NaiveDateTime;

pub const SUPPLIER_NOT_FOUND: &str = "supplier not found";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplierStatus {
    Active,
    Inactive,
}

impl SupplierStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Supplier {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub tax_id: String,
    pub payment_terms: String,
    pub notes: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Supplier {
    pub fn has_contact_info(&self) -> bool {
        !self.email.is_empty() || !self.phone.is_empty()
    }

    pub fn has_address(&self) -> bool {
        !self.address.trim().is_empty() && !self.city.trim().is_empty()
    }

    pub fn display_name(&self) -> String {
        self.name.trim().to_string()
    }

    pub fn status(&self) -> SupplierStatus {
        if self.is_active {
            SupplierStatus::Active
        } else {
            SupplierStatus::Inactive
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SupplierInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub tax_id: String,
    pub payment_terms: String,
    pub notes: String,
    pub is_active: bool,
}

impl SupplierInput {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("supplier name is required".to_string());
        }
        if !self.email.is_empty() && !looks_like_email(&self.email) {
            return Err("supplier email is invalid".to_string());
        }
        Ok(())
    }
}

fn looks_like_email(value: &str) -> bool {
    let mut parts = value.split('@');
    let Some(local) = parts.next() else {
        return false;
    };
    let Some(domain) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    !local.is_empty()
        && !domain.is_empty()
        && !local.chars().any(char::is_whitespace)
        && !domain.chars().any(char::is_whitespace)
}

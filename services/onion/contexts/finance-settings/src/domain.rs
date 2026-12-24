use onion_platform::http::valid_email;

pub const DEFAULT_BRAND_COLOR: &str = "#10b981";
pub const DEFAULT_INVOICE_PREFIX: &str = "INV";

/// What a business saved. Absent until the first save.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub company_name: String,
    pub billing_email: String,
    pub brand_color: String,
    pub invoice_prefix: String,
    pub invoice_notes: String,
    pub updated_at: String,
}

/// Everything the settings read from the business and its Finance records.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub business_name: String,
    pub currency: String,
    pub default_tax_rate: Option<f64>,
    pub saved: Option<Saved>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FinanceSettings {
    pub company_name: String,
    pub billing_email: String,
    pub brand_color: String,
    pub invoice_prefix: String,
    pub invoice_notes: String,
    pub currency: String,
    pub default_tax_rate: f64,
    pub updated_at: Option<String>,
}

impl FinanceSettings {
    pub fn saved(&self) -> bool {
        self.updated_at.is_some()
    }
}

impl From<Snapshot> for FinanceSettings {
    fn from(snapshot: Snapshot) -> Self {
        let default_tax_rate = snapshot.default_tax_rate.unwrap_or(0.0);
        match snapshot.saved {
            Some(saved) => Self {
                company_name: saved.company_name,
                billing_email: saved.billing_email,
                brand_color: saved.brand_color,
                invoice_prefix: saved.invoice_prefix,
                invoice_notes: saved.invoice_notes,
                currency: snapshot.currency,
                default_tax_rate,
                updated_at: Some(saved.updated_at),
            },
            None => Self {
                company_name: snapshot.business_name,
                billing_email: String::new(),
                brand_color: DEFAULT_BRAND_COLOR.to_string(),
                invoice_prefix: DEFAULT_INVOICE_PREFIX.to_string(),
                invoice_notes: String::new(),
                currency: snapshot.currency,
                default_tax_rate,
                updated_at: None,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsInput {
    pub company_name: String,
    pub billing_email: String,
    pub brand_color: String,
    pub invoice_prefix: String,
    pub invoice_notes: String,
}

#[derive(Debug, PartialEq)]
pub enum SettingsError {
    /// The business is missing or inactive.
    NoBusiness,
    Invalid(&'static str),
    Storage(String),
}

impl From<sqlx::Error> for SettingsError {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

impl SettingsInput {
    /// Trims what a person typed and checks what the contract cannot.
    pub fn normalized(self) -> Result<Self, SettingsError> {
        let input = Self {
            company_name: self.company_name.trim().to_string(),
            billing_email: self.billing_email.trim().to_string(),
            brand_color: self.brand_color.to_ascii_lowercase(),
            invoice_prefix: self.invoice_prefix,
            invoice_notes: self.invoice_notes.trim_end().to_string(),
        };
        if !input.billing_email.is_empty() && !valid_email(&input.billing_email) {
            return Err(SettingsError::Invalid(
                "billing_email must be empty or a valid email",
            ));
        }
        Ok(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(email: &str) -> SettingsInput {
        SettingsInput {
            company_name: "  Two Shots  ".into(),
            billing_email: email.into(),
            brand_color: "#ABCDEF".into(),
            invoice_prefix: "TS".into(),
            invoice_notes: "Thanks\n\n".into(),
        }
    }

    #[test]
    fn trims_names_and_lowercases_the_colour() {
        let normalized = input(" billing@example.com ").normalized().unwrap();
        assert_eq!(normalized.company_name, "Two Shots");
        assert_eq!(normalized.billing_email, "billing@example.com");
        assert_eq!(normalized.brand_color, "#abcdef");
        assert_eq!(normalized.invoice_notes, "Thanks");
        assert!(input("").normalized().is_ok());
    }

    #[test]
    fn rejects_an_email_that_is_not_one() {
        for email in ["billing", "a@", "@b.com", "a b@c.com"] {
            assert!(matches!(
                input(email).normalized(),
                Err(SettingsError::Invalid(_))
            ));
        }
    }

    #[test]
    fn falls_back_to_the_business_before_the_first_save() {
        let settings = FinanceSettings::from(Snapshot {
            business_name: "Two Shots Coffee".into(),
            currency: "LBP".into(),
            default_tax_rate: None,
            saved: None,
        });
        assert_eq!(settings.company_name, "Two Shots Coffee");
        assert_eq!(settings.invoice_prefix, DEFAULT_INVOICE_PREFIX);
        assert_eq!(settings.brand_color, DEFAULT_BRAND_COLOR);
        assert_eq!(settings.currency, "LBP");
        assert_eq!(settings.default_tax_rate, 0.0);
        assert!(!settings.saved());
    }
}

use chrono::NaiveDate;
use voxie_contracts::contracts::pos::customer::v1::types::{CreateCustomerRequest, Customer};
pub fn contact(input: CreateCustomerRequest) -> Result<Customer, &'static str> {
    let first_name = input.first_name.trim().to_owned();
    if first_name.is_empty() {
        return Err("First name is required");
    }
    let clean = |value: Option<String>| value.unwrap_or_default().trim().to_owned();
    let email = clean(input.email);
    if !email.is_empty() && !email.contains('@') {
        return Err("Email address is invalid");
    }
    Ok(Customer {
        id: 0,
        first_name,
        last_name: clean(input.last_name),
        email,
        phone: clean(input.phone),
        loyalty_points: Some(0),
    })
}
pub fn prefix(query: &str) -> String {
    query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|v| !v.is_empty())
        .map(|v| format!("+{v}*"))
        .collect::<Vec<_>>()
        .join(" ")
}
pub struct Page {
    pub business: i64,
    pub location: i64,
    pub party: i64,
    pub limit: i64,
    pub offset: i64,
}
impl Page {
    pub fn trim<T>(&self, items: &mut Vec<T>) -> bool {
        let more = items.len() > self.limit as usize;
        items.truncate(self.limit as usize);
        more
    }
}
pub fn overdue(status: &str, due: NaiveDate, today: NaiveDate) -> bool {
    status == "overdue" || due < today
}
pub fn pattern(query: &str) -> String {
    format!(
        "%{}%",
        query
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contact_search_and_creation_preserve_non_latin_names() {
        assert_eq!(prefix(" +ABC-12* محمد "), "+abc* +12* +محمد*");
        let input = |name: &str, email: &str| CreateCustomerRequest {
            first_name: name.into(),
            email: Some(email.into()),
            ..Default::default()
        };
        assert!(contact(input("  ", "")).is_err());
        assert!(contact(input("محمد", "invalid")).is_err());
        let c = contact(input(" محمد ", " a@b ")).unwrap();
        assert_eq!(
            (c.first_name.as_str(), c.email.as_str(), c.loyalty_points),
            ("محمد", "a@b", Some(0))
        );
    }
    #[test]
    fn today_is_not_late_unless_marked_overdue() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert!(!overdue("sent", today, today));
        assert!(overdue("overdue", today, today));
        assert!(overdue("pending", today.pred_opt().unwrap(), today));
        assert_eq!(pattern(" 10%_A\\B "), r"%10\%\_A\\B%");
    }
}

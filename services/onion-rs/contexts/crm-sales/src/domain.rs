#[derive(Default)]
pub struct Lead {
    pub first: String,
    pub last: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub website: String,
    pub source: String,
    pub notes: String,
}
pub fn digits(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_digit)
        .take(32)
        .collect()
}
fn trim(value: &str, max: usize) -> String {
    value
        .trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .into()
}
impl Lead {
    pub fn normalize(&mut self) -> Result<(), String> {
        self.first = trim(&self.first, 100);
        self.last = trim(&self.last, 100);
        self.email = trim(&self.email, 255).to_lowercase();
        self.phone = trim(&self.phone, 50);
        self.company = trim(&self.company, 255);
        self.website = trim(&self.website, 255);
        self.source = trim(&self.source, 100);
        self.notes = self.notes.trim().into();
        if self.first.is_empty() && self.last.is_empty() && self.company.is_empty() {
            return Err("a lead needs a company or a person's name".into());
        }
        if !self.email.is_empty()
            && (!self
                .email
                .rsplit_once('@')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
                || self.email.contains([' ', '\t', '\r', '\n', ',', ';']))
        {
            return Err(format!("{:?} is not an email address", self.email));
        }
        if !self.phone.is_empty() && digits(&self.phone).is_empty() {
            return Err(format!("{:?} is not a phone number", self.phone));
        }
        Ok(())
    }
    pub fn display_name(&self) -> String {
        if self.company.is_empty() {
            format!("{} {}", self.first, self.last).trim().into()
        } else {
            self.company.clone()
        }
    }
}

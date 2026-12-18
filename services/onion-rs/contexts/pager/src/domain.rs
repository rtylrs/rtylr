pub struct Venue {
    pub name: String,
    pub logo_url: String,
    pub enabled: bool,
    pub customer_numbers: bool,
}

pub enum PagerError {
    VenueNotFound,
    Internal,
}

use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Theme {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub primary_color: String,
    pub font: String,
    pub header_style: String,
    pub footer_style: String,
    pub custom_css: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ThemeInput {
    pub name: String,
    pub primary_color: String,
    pub font: String,
    pub header_style: String,
    pub footer_style: String,
    pub custom_css: String,
}

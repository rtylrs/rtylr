#[derive(Default)]
pub struct EmailTestService;

impl EmailTestService {
    pub fn new() -> Self {
        Self
    }

    pub fn verify_connection(&self) -> serde_json::Value {
        serde_json::json!({
            "message": "SMTP connection verified",
        })
    }
}

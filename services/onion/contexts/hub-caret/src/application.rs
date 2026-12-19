use crate::domain::{tool_allowed_for_mode, CaretMode, ToolDef};
use crate::infrastructure::catalog::CORE_TOOLS;

#[derive(Default)]
pub struct CaretService;

impl CaretService {
    pub fn new() -> Self {
        Self
    }

    pub fn list_tools(&self, raw_mode: &str) -> Vec<ToolDef> {
        let mode = CaretMode::parse(raw_mode);
        CORE_TOOLS
            .iter()
            .copied()
            .filter(|tool| tool_allowed_for_mode(mode, tool))
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub module: &'static str,
    pub scope: &'static str,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretMode {
    Ask,
    Agent,
    Analyst,
    Support,
}

impl CaretMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "agent" => Self::Agent,
            "analyst" => Self::Analyst,
            "support" => Self::Support,
            _ => Self::Ask,
        }
    }

    pub fn allows_tools(self) -> bool {
        self != Self::Support
    }
}

pub fn tool_allowed_for_mode(mode: CaretMode, tool: &ToolDef) -> bool {
    if !mode.allows_tools() {
        return false;
    }
    match mode {
        CaretMode::Agent => true,
        CaretMode::Ask | CaretMode::Analyst => tool.scope == "read",
        CaretMode::Support => false,
    }
}

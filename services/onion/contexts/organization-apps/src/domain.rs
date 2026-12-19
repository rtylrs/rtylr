#[derive(Debug, Clone, Default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub is_enabled: bool,
    pub addon_gated: String,
}

pub fn available_apps() -> Vec<App> {
    vec![
        App {
            id: "pos".to_string(),
            name: "Point of Sale".to_string(),
            description: "Manage in-store and online sales".to_string(),
            icon: "shopping-cart".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "erp".to_string(),
            name: "Inventory & Supply".to_string(),
            description: "Track inventory, suppliers, and purchase orders".to_string(),
            icon: "package".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "hr".to_string(),
            name: "Human Resources".to_string(),
            description: "Manage staff, shifts, payroll, and time off".to_string(),
            icon: "users".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "crm".to_string(),
            name: "Customer Relations".to_string(),
            description: "Customer management, loyalty, and campaigns".to_string(),
            icon: "heart".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "finance".to_string(),
            name: "Finance".to_string(),
            description: "Invoices, expenses, and tax management".to_string(),
            icon: "dollar-sign".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "flow".to_string(),
            name: "Flow".to_string(),
            description: "Projects, tasks, and workspaces".to_string(),
            icon: "activity".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
        App {
            id: "insights".to_string(),
            name: "Insights".to_string(),
            description: "Analytics, reports, and business intelligence".to_string(),
            icon: "bar-chart".to_string(),
            is_enabled: true,
            addon_gated: String::new(),
        },
    ]
}

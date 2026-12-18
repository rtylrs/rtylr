//! Per-device register configuration, stored in the desktop settings under
//! the `pos` module key: terminal assignment, printer, drawer, KDS hardware
//! and workstation preferences. Business-wide POS settings (profile,
//! features, receipt footer) come from the server.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TerminalContext {
    pub business_id: i64,
    pub location_id: i64,
    pub location_name: String,
    pub terminal_id: i64,
    pub terminal_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterConfig {
    /// `windows`, `serial` or `network`.
    pub transport: String,
    /// Windows spooler printer name.
    pub name: String,
    pub serial_port: String,
    pub serial_baud: u32,
    pub network_host: String,
    pub network_port: u16,
    pub copies: u8,
    pub kick_drawer: bool,
    /// 2 or 5.
    pub drawer_pin: u8,
}

impl Default for PrinterConfig {
    fn default() -> Self {
        Self {
            transport: if cfg!(windows) { "windows" } else { "network" }.into(),
            name: String::new(),
            serial_port: String::new(),
            serial_baud: 9600,
            network_host: String::new(),
            network_port: 9100,
            copies: 1,
            kick_drawer: true,
            drawer_pin: 2,
        }
    }
}

impl PrinterConfig {
    pub fn is_configured(&self) -> bool {
        match self.transport.as_str() {
            "windows" => !self.name.trim().is_empty(),
            "serial" => !self.serial_port.trim().is_empty(),
            "network" => !self.network_host.trim().is_empty(),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KdsHardware {
    /// `none`, `serial` or `network`.
    pub transport: String,
    pub serial_port: String,
    pub serial_baud: u32,
    pub network_host: String,
    pub network_port: u16,
}

impl Default for KdsHardware {
    fn default() -> Self {
        Self {
            transport: "none".into(),
            serial_port: String::new(),
            serial_baud: 9600,
            network_host: String::new(),
            network_port: 9000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PosConfig {
    pub terminal: Option<TerminalContext>,
    /// Sent when registering a terminal; stable per install.
    pub device_id: String,
    pub printer: PrinterConfig,
    pub kds: KdsHardware,
    pub kds_station: String,
    pub business_address: String,
    pub business_phone: String,
    /// ISO code used to display money; the POS contracts carry none.
    pub currency: String,
    /// Minutes without input before the operator is signed out; 0 = never.
    pub auto_logout_minutes: u32,
    pub quick_access_sidebar: bool,
}

impl Default for PosConfig {
    fn default() -> Self {
        Self {
            terminal: None,
            device_id: String::new(),
            printer: PrinterConfig::default(),
            kds: KdsHardware::default(),
            kds_station: "all".into(),
            business_address: String::new(),
            business_phone: String::new(),
            currency: "USD".into(),
            auto_logout_minutes: 10,
            quick_access_sidebar: true,
        }
    }
}

/// Business-wide feature switches (`pos/settings/v1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Feature {
    #[default]
    Always,
    Tables,
    KitchenDisplay,
    Modifiers,
    Combos,
    GiftCards,
    Customers,
    Inventory,
    CashDrawer,
}

pub fn feature_on(
    f: &rtylr_api::contracts::pos::settings::v1::POSFeatureSettings,
    feature: Feature,
) -> bool {
    match feature {
        Feature::Always => true,
        Feature::Tables => f.tables,
        Feature::KitchenDisplay => f.kitchen_display,
        Feature::Modifiers => f.modifiers,
        Feature::Combos => f.combos,
        Feature::GiftCards => f.gift_cards,
        Feature::Customers => f.customers,
        Feature::Inventory => f.inventory,
        Feature::CashDrawer => f.cash_drawer,
    }
}

/// Feature defaults for a business profile, as the web POS seeds them.
pub fn profile_defaults(
    profile: &str,
) -> rtylr_api::contracts::pos::settings::v1::POSFeatureSettings {
    let restaurant = profile == "restaurant";
    let food = restaurant || profile == "quick_service";
    rtylr_api::contracts::pos::settings::v1::POSFeatureSettings {
        tables: restaurant,
        kitchen_display: food,
        modifiers: food,
        combos: food,
        tips: food,
        gift_cards: true,
        customers: true,
        inventory: true,
        cash_drawer: true,
    }
}

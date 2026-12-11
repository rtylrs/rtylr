//! Printer, cash drawer and KDS calls. Every function blocks on I/O: run
//! them with `spawn_blocking`.

use crate::config::{KdsHardware, PrinterConfig};
use rtylr_hardware::hardware::kds::formatter::KdsTicket;
use rtylr_hardware::hardware::receipt_builder::ReceiptData;
use rtylr_hardware::{drawer, kds, printer, receipt};

#[derive(Debug, Clone, PartialEq)]
pub enum PrintOutcome {
    Ok,
    NotConfigured,
    PrintFailed(String),
    DrawerFailed(String),
}

fn printer_target(p: &PrinterConfig) -> receipt::PrinterConfig {
    match p.transport.as_str() {
        "serial" => receipt::PrinterConfig { transport: "serial".into(), target: p.serial_port.clone(), port: Some(p.serial_baud) },
        "network" => {
            receipt::PrinterConfig { transport: "network".into(), target: p.network_host.clone(), port: Some(p.network_port as u32) }
        }
        _ => receipt::PrinterConfig { transport: "windows".into(), target: p.name.clone(), port: None },
    }
}

/// Prints `copies` receipts. For serial/network printers the drawer kick is
/// embedded in the first receipt; Windows printers get a separate spooler
/// kick, which is more reliable there.
pub fn print_receipt(p: &PrinterConfig, data: ReceiptData, kick: bool) -> PrintOutcome {
    if !p.is_configured() {
        return PrintOutcome::NotConfigured;
    }
    let windows = p.transport == "windows";
    let copies = p.copies.clamp(1, 5);
    for copy in 0..copies {
        let mut one = clone_receipt(&data);
        one.open_drawer = kick && !windows && copy == 0;
        if let Err(e) = receipt::print_receipt(printer_target(p), one) {
            // A failed print must not keep the cash locked in.
            if kick {
                if let Err(d) = open_drawer(p) {
                    return PrintOutcome::DrawerFailed(format!("{e}; {d}"));
                }
            }
            return PrintOutcome::PrintFailed(e);
        }
    }
    if kick && windows {
        if let Err(e) = printer::open_cash_drawer(p.name.clone()) {
            return PrintOutcome::DrawerFailed(e);
        }
    }
    PrintOutcome::Ok
}

fn clone_items(d: &ReceiptData) -> Vec<rtylr_hardware::hardware::receipt_builder::ReceiptItem> {
    d.items
        .iter()
        .map(|i| rtylr_hardware::hardware::receipt_builder::ReceiptItem {
            name: i.name.clone(),
            quantity: i.quantity,
            unit_price: i.unit_price,
            total: i.total,
            modifiers: i.modifiers.clone(),
            notes: i.notes.clone(),
        })
        .collect()
}

fn clone_receipt(d: &ReceiptData) -> ReceiptData {
    ReceiptData {
        business_name: d.business_name.clone(),
        business_address: d.business_address.clone(),
        business_phone: d.business_phone.clone(),
        order_number: d.order_number.clone(),
        full_order_number: d.full_order_number.clone(),
        order_type: d.order_type.clone(),
        cashier_name: d.cashier_name.clone(),
        table_number: d.table_number.clone(),
        items: clone_items(d),
        subtotal: d.subtotal,
        tax_amount: d.tax_amount,
        discount_amount: d.discount_amount,
        tip_amount: d.tip_amount,
        total: d.total,
        payment_method: d.payment_method.clone(),
        amount_paid: d.amount_paid,
        change_due: d.change_due,
        footer_message: d.footer_message.clone(),
        rennili_url: d.rennili_url.clone(),
        open_drawer: d.open_drawer,
        drawer_pin: d.drawer_pin,
    }
}

/// Kicks the drawer through the configured printer.
pub fn open_drawer(p: &PrinterConfig) -> Result<String, String> {
    let pin = if p.drawer_pin == 5 { 5 } else { 2 };
    match p.transport.as_str() {
        "serial" => drawer::open_cash_drawer_serial(p.serial_port.clone(), p.serial_baud, pin),
        "network" => drawer::open_cash_drawer_network(p.network_host.clone(), p.network_port, pin),
        _ => printer::open_cash_drawer(p.name.clone()),
    }
}

pub fn send_kds(k: &KdsHardware, ticket: KdsTicket) -> Result<String, String> {
    match k.transport.as_str() {
        "serial" if !k.serial_port.trim().is_empty() => kds::send_kds_ticket_serial(k.serial_port.clone(), k.serial_baud, ticket),
        "network" if !k.network_host.trim().is_empty() => kds::send_kds_ticket_network(k.network_host.clone(), k.network_port, ticket),
        _ => Err("KDS hardware is not configured".into()),
    }
}

pub fn health(p: &PrinterConfig, k: &KdsHardware) -> rtylr_hardware::health::HardwareHealthReport {
    let some = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
    let cfg = rtylr_hardware::health::HealthCheckConfig {
        printer_transport: p.transport.clone(),
        printer_serial_port: (p.transport == "serial").then(|| p.serial_port.clone()),
        printer_baud_rate: (p.transport == "serial").then_some(p.serial_baud),
        printer_host: if p.transport == "network" { some(&p.network_host) } else { None },
        printer_port: (p.transport == "network").then_some(p.network_port),
        printer_name: if p.transport == "windows" { some(&p.name) } else { None },
        drawer_transport: Some("printer".into()),
        drawer_serial_port: None,
        drawer_baud_rate: None,
        drawer_host: None,
        drawer_port: None,
        kds_transport: k.transport.clone(),
        kds_serial_port: (k.transport == "serial").then(|| k.serial_port.clone()),
        kds_baud_rate: (k.transport == "serial").then_some(k.serial_baud),
        kds_host: if k.transport == "network" { some(&k.network_host) } else { None },
        kds_port: (k.transport == "network").then_some(k.network_port),
        retry_count: Some(1),
    };
    rtylr_hardware::health::check_hardware(cfg)
}

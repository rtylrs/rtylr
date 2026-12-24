//! Pure ESC/POS receipt-byte builder.
//!
//! All I/O lives in `crate::transport`; this module is `no_std`-compatible in
//! spirit - just inputs in, bytes out, no side effects.

use serde::Deserialize;

use crate::hardware::escpos::{
    write_qr_code, ALIGN_CENTER, ALIGN_LEFT, BOLD_OFF, BOLD_ON, CHAR_SIZE_1X, CHAR_SIZE_2X, CUT,
    DRAWER_PIN2, DRAWER_PIN5, FEED_4, FONT_A, FONT_B, INIT, LF, SIZE_DOUBLE, SIZE_NORMAL,
};
use crate::util::fmt::{wrap_text, write_padded_pair, write_row, RECEIPT_WIDTH};
use crate::util::time::format_timestamp;
use crate::validation::text::printable_note;

pub const MAX_NOTE_CHARS: usize = 500;

#[derive(Deserialize)]
pub struct ReceiptItem {
    pub name: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub total: f64,
    pub modifiers: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PaymentStatus {
    Unpaid,
    Partial,
    #[default]
    Paid,
    Refunded,
}

#[derive(Deserialize)]
pub struct ReceiptData {
    pub business_name: String,
    pub business_address: Option<String>,
    pub business_phone: Option<String>,
    /// The number the customer is called by, printed large.
    pub order_number: String,
    /// The full POS order number, printed small under it when it differs.
    #[serde(default)]
    pub full_order_number: Option<String>,
    pub order_type: Option<String>,
    pub cashier_name: Option<String>,
    pub table_number: Option<String>,
    pub items: Vec<ReceiptItem>,
    /// What the customer wrote on the whole order, printed under the items.
    #[serde(default)]
    pub order_note: Option<String>,
    #[serde(default)]
    pub delivery_address: Option<String>,
    pub subtotal: f64,
    pub tax_amount: f64,
    pub discount_amount: f64,
    pub tip_amount: f64,
    pub total: f64,
    pub payment_method: String,
    pub amount_paid: f64,
    pub change_due: f64,
    #[serde(default)]
    pub payment_status: PaymentStatus,
    pub footer_message: Option<String>,
    /// Rennili ticket URL, printed as a QR under the footer.
    #[serde(default)]
    pub rennili_url: Option<String>,
    /// If true, send drawer kick immediately before the cut.
    pub open_drawer: bool,
    /// Which pin to kick: 2 or 5.
    pub drawer_pin: Option<u8>,
}

pub const RENNILI_QR_CAPTION: &str = "Scan for a ring when your order is ready";

pub fn build_receipt(data: &ReceiptData) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::with_capacity(2048);

    let push = |buf: &mut Vec<u8>, bytes: &[u8]| buf.extend_from_slice(bytes);
    let text = |buf: &mut Vec<u8>, s: &str| buf.extend_from_slice(s.as_bytes());

    push(&mut buf, INIT);

    // Header
    push(&mut buf, ALIGN_CENTER);
    push(&mut buf, BOLD_ON);
    push(&mut buf, SIZE_DOUBLE);
    text(&mut buf, &data.business_name);
    push(&mut buf, LF);
    push(&mut buf, SIZE_NORMAL);
    push(&mut buf, BOLD_OFF);

    if let Some(ref addr) = data.business_address {
        text(&mut buf, addr);
        push(&mut buf, LF);
    }
    if let Some(ref phone) = data.business_phone {
        text(&mut buf, phone);
        push(&mut buf, LF);
    }
    push(&mut buf, LF);

    push(&mut buf, CHAR_SIZE_2X);
    push(&mut buf, BOLD_ON);
    text(&mut buf, &format!("Order #{}", data.order_number));
    push(&mut buf, BOLD_OFF);
    push(&mut buf, CHAR_SIZE_1X);
    push(&mut buf, LF);
    if let Some(full) = data.full_order_number.as_deref().map(str::trim) {
        if !full.is_empty() && full != data.order_number.trim() {
            text(&mut buf, full);
            push(&mut buf, LF);
        }
    }
    push(&mut buf, LF);

    push(&mut buf, ALIGN_LEFT);
    write_order_note(&mut buf, data.order_note.as_deref());

    // Order meta

    if let Some(ref ot) = data.order_type {
        text(&mut buf, ot);
        push(&mut buf, LF);
    }

    if let Some(ref table) = data.table_number {
        text(&mut buf, &format!("Table: {}", table));
        push(&mut buf, LF);
    }
    if let Some(ref cashier) = data.cashier_name {
        text(&mut buf, &format!("Cashier: {}", cashier));
        push(&mut buf, LF);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    text(&mut buf, &format_timestamp(now));
    push(&mut buf, LF);

    text(&mut buf, &"-".repeat(RECEIPT_WIDTH));
    push(&mut buf, LF);

    // Items
    for item in &data.items {
        push(&mut buf, BOLD_ON);
        // Two small format! calls instead of four intermediate Strings
        // (qty_name + " ".repeat + concat) per item row.
        write_padded_pair(
            &mut buf,
            &format!("{:.0}x {}", item.quantity, item.name),
            &format!("{:.2}", item.total),
            RECEIPT_WIDTH,
        );
        push(&mut buf, BOLD_OFF);
        push(&mut buf, LF);

        if item.quantity > 1.0 {
            text(&mut buf, &format!("  @ {:.2} each", item.unit_price));
            push(&mut buf, LF);
        }

        for m in &item.modifiers {
            text(&mut buf, &format!("  + {}", m));
            push(&mut buf, LF);
        }

        write_item_note(&mut buf, item.notes.as_deref());
    }

    let address = customer_text(data.delivery_address.as_deref());
    if !address.is_empty() {
        text(&mut buf, &"-".repeat(RECEIPT_WIDTH));
        push(&mut buf, LF);
        text(&mut buf, &format!("Delivery address: {}", address));
        push(&mut buf, LF);
    }

    // Totals
    text(&mut buf, &"-".repeat(RECEIPT_WIDTH));
    push(&mut buf, LF);

    write_row(&mut buf, "Subtotal", &format!("{:.2}", data.subtotal), RECEIPT_WIDTH);

    if data.discount_amount > 0.0 {
        write_row(&mut buf, "Discount", &format!("-{:.2}", data.discount_amount), RECEIPT_WIDTH);
    }
    if data.tax_amount > 0.0 {
        write_row(&mut buf, "Tax", &format!("{:.2}", data.tax_amount), RECEIPT_WIDTH);
    }
    if data.tip_amount > 0.0 {
        write_row(&mut buf, "Tip", &format!("{:.2}", data.tip_amount), RECEIPT_WIDTH);
    }

    push(&mut buf, BOLD_ON);
    write_row(&mut buf, "TOTAL", &format!("{:.2}", data.total), RECEIPT_WIDTH);
    push(&mut buf, BOLD_OFF);

    text(&mut buf, &"-".repeat(RECEIPT_WIDTH));
    push(&mut buf, LF);

    write_payment(&mut buf, data);

    push(&mut buf, LF);

    // Footer
    push(&mut buf, ALIGN_CENTER);
    if let Some(ref footer) = data.footer_message {
        text(&mut buf, footer);
        push(&mut buf, LF);
    } else {
        text(&mut buf, "Thank you for your visit!");
        push(&mut buf, LF);
    }
    if let Some(url) = data.rennili_url.as_deref().filter(|u| !u.is_empty()) {
        write_rennili_qr(&mut buf, url);
    }
    push(&mut buf, LF);

    // Drawer kick before cut so the printer finishes printing first
    if data.open_drawer {
        let pin = data.drawer_pin.unwrap_or(2);
        if pin == 5 {
            push(&mut buf, DRAWER_PIN5);
        } else {
            push(&mut buf, DRAWER_PIN2);
        }
    }

    push(&mut buf, FEED_4);
    push(&mut buf, CUT);

    buf
}

fn write_payment(buf: &mut Vec<u8>, data: &ReceiptData) {
    if data.payment_status == PaymentStatus::Unpaid {
        buf.extend_from_slice(ALIGN_CENTER);
        buf.extend_from_slice(BOLD_ON);
        buf.extend_from_slice(b"NOT PAID");
        buf.extend_from_slice(BOLD_OFF);
        buf.extend_from_slice(LF);
        buf.extend_from_slice(ALIGN_LEFT);
        return;
    }

    write_row(
        buf,
        &data.payment_method.to_uppercase(),
        &format!("{:.2}", data.amount_paid),
        RECEIPT_WIDTH,
    );
    if data.change_due > 0.0 {
        write_row(buf, "Change", &format!("{:.2}", data.change_due), RECEIPT_WIDTH);
    }

    let closing_row = match data.payment_status {
        PaymentStatus::Partial => {
            Some(("Balance due", format!("{:.2}", data.total - data.amount_paid)))
        }
        PaymentStatus::Refunded => {
            Some(("REFUNDED", format!("-{:.2}", data.amount_paid - data.change_due)))
        }
        PaymentStatus::Unpaid | PaymentStatus::Paid => None,
    };
    if let Some((label, value)) = closing_row {
        buf.extend_from_slice(BOLD_ON);
        write_row(buf, label, &value, RECEIPT_WIDTH);
        buf.extend_from_slice(BOLD_OFF);
    }
}

/// Customers write these, so they are cleaned here rather than refused.
fn customer_text(value: Option<&str>) -> String {
    printable_note(value.unwrap_or_default(), MAX_NOTE_CHARS).replace('\t', " ")
}

/// Under its item, in bold, with later lines lined up under the first.
fn write_item_note(buf: &mut Vec<u8>, note: Option<&str>) {
    const MARK: &str = "  >> ";
    let note = customer_text(note);
    if note.is_empty() {
        return;
    }
    buf.extend_from_slice(BOLD_ON);
    for (i, line) in wrap_text(&note, RECEIPT_WIDTH - MARK.len()).iter().enumerate() {
        let start = if i == 0 { MARK } else { "     " };
        buf.extend_from_slice(start.as_bytes());
        buf.extend_from_slice(line.as_bytes());
        buf.extend_from_slice(LF);
    }
    buf.extend_from_slice(BOLD_OFF);
}

/// A framed note, then a blank line. The side borders need one column per
/// character, which only plain ASCII promises: a note in Arabic, or with an
/// accent or an emoji, keeps the lines above and below it and no sides.
fn write_order_note(buf: &mut Vec<u8>, note: Option<&str>) {
    const TITLE: &str = "ORDER NOTE";
    let note = customer_text(note);
    if note.is_empty() {
        return;
    }
    let inner = RECEIPT_WIDTH - 4;
    let edge = format!("+{}+\n", "-".repeat(RECEIPT_WIDTH - 2));
    let sides = note.is_ascii();

    buf.extend_from_slice(BOLD_ON);
    buf.extend_from_slice(edge.as_bytes());
    for line in std::iter::once(TITLE.to_string()).chain(wrap_text(&note, inner)) {
        if sides {
            buf.extend_from_slice(format!("| {line:<inner$} |").as_bytes());
        } else {
            buf.extend_from_slice(line.as_bytes());
        }
        buf.extend_from_slice(LF);
    }
    buf.extend_from_slice(edge.as_bytes());
    buf.extend_from_slice(BOLD_OFF);
    buf.extend_from_slice(LF);
}

/// Caption, QR, then the link in the small font for printers that skip
/// `GS ( k` and print nothing where the symbol would be.
fn write_rennili_qr(buf: &mut Vec<u8>, url: &str) {
    buf.extend_from_slice(LF);
    buf.extend_from_slice(RENNILI_QR_CAPTION.as_bytes());
    buf.extend_from_slice(LF);
    write_qr_code(buf, url.as_bytes());
    buf.extend_from_slice(LF);
    buf.extend_from_slice(FONT_B);
    let link = url.strip_prefix("https://").unwrap_or(url);
    buf.extend_from_slice(link.as_bytes());
    buf.extend_from_slice(LF);
    buf.extend_from_slice(FONT_A);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_receipt() -> ReceiptData {
        ReceiptData {
            business_name: "Test Cafe".to_string(),
            business_address: Some("123 Main St".to_string()),
            business_phone: Some("555-1234".to_string()),
            order_number: "ORD-001".to_string(),
            full_order_number: None,
            order_type: Some("Dine In".to_string()),
            cashier_name: Some("Alice".to_string()),
            table_number: Some("5".to_string()),
            items: vec![ReceiptItem {
                name: "Espresso".to_string(),
                quantity: 2.0,
                unit_price: 3.50,
                total: 7.00,
                modifiers: vec!["Extra shot".to_string()],
                notes: None,
            }],
            order_note: None,
            delivery_address: None,
            subtotal: 7.00,
            tax_amount: 0.63,
            discount_amount: 0.0,
            tip_amount: 1.40,
            total: 9.03,
            payment_method: "Cash".to_string(),
            amount_paid: 10.00,
            change_due: 0.97,
            payment_status: PaymentStatus::Paid,
            footer_message: Some("Thanks!".to_string()),
            rennili_url: None,
            open_drawer: false,
            drawer_pin: None,
        }
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    const URL: &str = "https://rennili.rtylr.com/t/AbCdEfGhIjKlMnOpQrStUvWxYz012345";

    #[test]
    fn prints_the_short_number_large_with_the_full_number_small_below() {
        let mut r = sample_receipt();
        r.order_number = "42".to_string();
        r.full_order_number = Some("ORD-20261201-0042".to_string());
        let data = build_receipt(&r);

        let mut expected = vec![0x1D, 0x21, 0x11, 0x1B, 0x45, 0x01];
        expected.extend_from_slice(b"Order #42");
        expected.extend_from_slice(&[0x1B, 0x45, 0x00, 0x1D, 0x21, 0x00, 0x0A]);
        expected.extend_from_slice(b"ORD-20261201-0042\n");
        assert!(contains(&data, &expected));
        assert!(position(&data, &expected) < position(&data, b"Espresso"));
    }

    #[test]
    fn skips_the_full_number_when_it_is_the_short_one() {
        let mut r = sample_receipt();
        r.order_number = "A17".to_string();
        r.full_order_number = Some("A17".to_string());
        let data = build_receipt(&r);

        let number_then_blank_line = b"Order #A17\x1B\x45\x00\x1D\x21\x00\x0A\x0A";
        assert!(contains(&data, number_then_blank_line));
        assert_eq!(String::from_utf8_lossy(&data).matches("A17").count(), 1);
    }

    #[test]
    fn prints_the_rennili_qr_after_the_footer_with_its_caption_and_link() {
        let mut r = sample_receipt();
        r.rennili_url = Some(URL.to_string());
        let data = build_receipt(&r);

        let mut expected = b"Thanks!\n\nScan for a ring when your order is ready\n".to_vec();
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x04, 0x00, 0x31, 0x41, 0x32, 0x00]);
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x43, 0x06]);
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x45, 0x31]);
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 63, 0x00, 0x31, 0x50, 0x30]);
        expected.extend_from_slice(URL.as_bytes());
        expected.extend_from_slice(&[0x1D, 0x28, 0x6B, 0x03, 0x00, 0x31, 0x51, 0x30, 0x0A]);
        expected.extend_from_slice(&[0x1B, 0x4D, 0x01]);
        expected.extend_from_slice(b"rennili.rtylr.com/t/AbCdEfGhIjKlMnOpQrStUvWxYz012345\n");
        expected.extend_from_slice(&[0x1B, 0x4D, 0x00]);
        assert!(contains(&data, &expected));
        assert!(data.ends_with(CUT));
    }

    #[test]
    fn frames_the_order_note_between_the_order_number_and_the_items() {
        let mut r = sample_receipt();
        r.order_note = Some("Ring twice, the bell is broken so please knock\nThanks".to_string());
        let data = build_receipt(&r);

        let expected = [
            "\x1B\x45\x01+----------------------------------------+",
            "| ORDER NOTE                             |",
            "| Ring twice, the bell is broken so      |",
            "| please knock                           |",
            "| Thanks                                 |",
            "+----------------------------------------+",
            "\x1B\x45\x00\n",
        ]
        .join("\n");
        let at = position(&data, expected.as_bytes()).expect("the framed note");
        assert!(position(&data, b"Order #").unwrap() < at);
        assert!(at < position(&data, b"Espresso").unwrap());
    }

    #[test]
    fn an_arabic_order_note_has_no_side_borders_to_misalign() {
        let mut r = sample_receipt();
        r.order_note = Some("بدون مكسرات".to_string());
        let data = build_receipt(&r);

        let edge = format!("+{}+", "-".repeat(RECEIPT_WIDTH - 2));
        assert!(contains(&data, format!("{edge}\nORDER NOTE\nبدون مكسرات\n{edge}\n").as_bytes()));
    }

    #[test]
    fn an_item_note_is_bold_and_its_lines_stay_under_each_other() {
        let mut r = sample_receipt();
        r.items[0].notes = Some("no sugar and please make it extra hot today".to_string());
        assert!(contains(
            &build_receipt(&r),
            b"\x1B\x45\x01  >> no sugar and please make it extra hot\n     today\n\x1B\x45\x00"
        ));
    }

    #[test]
    fn prints_the_delivery_address_between_the_items_and_the_totals() {
        let mut r = sample_receipt();
        r.delivery_address = Some("12 Hamra Street".to_string());

        let rule = "-".repeat(RECEIPT_WIDTH);
        let expected = format!("{rule}\nDelivery address: 12 Hamra Street\n{rule}\nSubtotal");
        assert!(contains(&build_receipt(&r), expected.as_bytes()));
    }

    #[test]
    fn a_receipt_without_notes_has_no_notes_block() {
        let mut r = sample_receipt();
        r.order_note = Some("  ".to_string());
        let data = build_receipt(&r);

        let rule = "-".repeat(RECEIPT_WIDTH);
        assert!(contains(&data, format!("  + Extra shot\n{rule}\nSubtotal").as_bytes()));
        assert!(!contains(&data, b"ORDER NOTE"));
        assert!(!contains(&data, b">>"));
    }

    #[test]
    fn an_item_note_cannot_send_the_printer_a_command() {
        let mut r = sample_receipt();
        r.items[0].notes = Some("\x1Bp\x00\x19\x7Fhi".to_string());
        assert!(contains(&build_receipt(&r), b"  >> phi\n"));
    }

    #[test]
    fn an_order_note_cannot_send_the_printer_a_command() {
        let mut r = sample_receipt();
        r.order_note = Some("\x1Bp\x00\x19\x7Fhi".to_string());
        assert!(contains(&build_receipt(&r), b"\n| phi "));
    }

    fn printed(status: PaymentStatus, method: &str, amount_paid: f64) -> String {
        let mut r = sample_receipt();
        r.payment_status = status;
        r.payment_method = method.to_string();
        r.amount_paid = amount_paid;
        r.change_due = 0.0;
        String::from_utf8_lossy(&build_receipt(&r)).to_string()
    }

    #[test]
    fn an_unpaid_receipt_says_so_and_prints_no_payment_line() {
        let text = printed(PaymentStatus::Unpaid, "", 0.0);
        assert!(text.contains("NOT PAID"));
        assert!(!text.contains("CASH") && !text.contains("0.00"));
    }

    #[test]
    fn a_partly_paid_receipt_prints_the_payment_and_the_balance() {
        let text = printed(PaymentStatus::Partial, "cash", 4.0);
        let row = |label: &str, value: &str| {
            format!("{label}{value:>width$}\n", width = RECEIPT_WIDTH - label.len())
        };
        assert!(text.contains(&row("CASH", "4.00")));
        assert!(text.contains(&row("Balance due", "5.03")));
    }

    #[test]
    fn a_paid_receipt_prints_the_payment_alone() {
        let text = printed(PaymentStatus::Paid, "cash", 9.03);
        assert!(text.contains("CASH"));
        for other in ["NOT PAID", "Balance due", "REFUNDED"] {
            assert!(!text.contains(other), "{other}");
        }
    }

    #[test]
    fn a_refunded_receipt_prints_the_money_given_back() {
        let text = printed(PaymentStatus::Refunded, "cash", 9.03);
        assert!(text.contains("CASH") && text.contains("REFUNDED") && text.contains("-9.03"));
    }

    #[test]
    fn prints_no_qr_without_a_rennili_url() {
        let data = build_receipt(&sample_receipt());
        assert!(!contains(&data, &[0x1D, 0x28, 0x6B]));
        assert!(!contains(&data, RENNILI_QR_CAPTION.as_bytes()));
    }

    #[test] fn build_receipt_is_non_empty() { assert!(!build_receipt(&sample_receipt()).is_empty()); }
    #[test] fn build_receipt_starts_with_init() { assert!(build_receipt(&sample_receipt()).starts_with(INIT)); }
    #[test] fn build_receipt_ends_with_cut() { assert!(build_receipt(&sample_receipt()).ends_with(CUT)); }

    #[test]
    fn build_receipt_contains_business_name() {
        let t = String::from_utf8_lossy(&build_receipt(&sample_receipt())).to_string();
        assert!(t.contains("Test Cafe"));
    }

    #[test]
    fn build_receipt_contains_item_name() {
        let t = String::from_utf8_lossy(&build_receipt(&sample_receipt())).to_string();
        assert!(t.contains("Espresso"));
    }

    #[test]
    fn build_receipt_includes_drawer_kick_when_enabled() {
        let mut r = sample_receipt();
        r.open_drawer = true;
        r.drawer_pin = Some(2);
        let data = build_receipt(&r);
        assert!(data.windows(5).any(|w| w == [0x1B, 0x70, 0x00, 0x19, 0xFA]));
    }

    #[test]
    fn build_receipt_no_drawer_kick_when_disabled() {
        let data = build_receipt(&sample_receipt());
        assert!(!data.windows(5).any(|w| w == [0x1B, 0x70, 0x00, 0x19, 0xFA]));
    }
}

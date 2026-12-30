use onion_finance_invoices::application::Invoices;
use onion_pos_cash_movements::register::PaymentNotices;
use std::sync::Arc;
use voxie_contracts::contracts::pos::cash::v1::types::CashMovement;

/// Announces a customer's payment at the till like one recorded in Finance.
pub(super) struct TillPayments(pub Arc<Invoices>);

impl PaymentNotices for TillPayments {
    fn paid(&self, entry: &CashMovement) {
        let invoices = self.0.clone();
        // Whoever stood at the till knows about it, not the account it is signed in with.
        let (business, person, id) = (entry.business_id, entry.employee_id, entry.id);
        tokio::spawn(async move { invoices.announce_till_payment(business, person, id).await });
    }
}

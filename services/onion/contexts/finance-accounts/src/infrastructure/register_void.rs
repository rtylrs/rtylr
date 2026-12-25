//! A Register entry the cashier undid. It is taken back out of the accounts
//! the entry was posted to, whatever its places map to by now.

use super::expense_review::was_published;
use super::register::{
    parse_thousandths, post_journal_entry, posted_lines, JournalEntry, JournalLine,
    RegisterPosting, SOURCE_REGISTER_ENTRY,
};
use sqlx::MySqlPool;

pub(super) const VOID: &str = "void";

pub(super) async fn post_register_void(
    pool: &MySqlPool,
    void: &RegisterPosting,
) -> Result<bool, String> {
    let (b, entry_id) = (void.business_id, void.voids_id);
    if entry_id <= 0 || entry_id == void.entry_id {
        return Err(format!(
            "register undo {} of business {b} names no entry",
            void.entry_id
        ));
    }
    let posted = posted_lines(pool, b, SOURCE_REGISTER_ENTRY, entry_id).await?;
    if posted.is_empty() {
        if was_published(pool, b, entry_id).await? {
            return Err(format!(
                "register entry {entry_id} of business {b} is not in the journal yet, so its undo waits"
            ));
        }
        return Ok(false);
    }
    let amount: i64 = posted.iter().map(|line| line.debit).sum();
    if amount != parse_thousandths(&void.amount)? {
        return Err(format!(
            "register entry {entry_id} of business {b} is not in the journal for the {} {} its undo {} takes back",
            void.currency, void.amount, void.entry_id
        ));
    }
    let lines: Vec<JournalLine> = posted
        .iter()
        .map(|line| JournalLine {
            account_id: line.account_id,
            debit: line.credit,
            credit: line.debit,
        })
        .collect();
    let mut description = "Register entry undone".to_string();
    for (before, part) in [(" at ", &void.location_name), (": ", &void.description)] {
        if !part.trim().is_empty() {
            description.push_str(before);
            description.push_str(part.trim());
        }
    }
    post_journal_entry(
        pool,
        &JournalEntry {
            business_id: b,
            source_type: SOURCE_REGISTER_ENTRY,
            source_id: void.entry_id,
            day: &void.occurred_on,
            description: &description,
        },
        &lines,
    )
    .await
}

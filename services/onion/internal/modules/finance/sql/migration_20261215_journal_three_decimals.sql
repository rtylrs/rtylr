-- The journal keeps three decimal places, so a currency with three, such as
-- the Kuwaiti dinar, posts exactly. Precision grows to 18 so the integer part
-- keeps the room it had at two places. Two place amounts keep their value.
ALTER TABLE finance_journal_lines
    MODIFY debit DECIMAL(18,3) DEFAULT '0.000',
    MODIFY credit DECIMAL(18,3) DEFAULT '0.000';

-- Register entries with a third decimal place were acknowledged without a
-- journal entry while the columns kept two. Send their facts again, so the
-- worker posts them now. A fact whose entry is already in the journal is left
-- alone, and posting is idempotent on the entry, so running this twice is safe.
UPDATE platform_events ev
LEFT JOIN finance_journal_entries e
       ON e.business_id = ev.business_id
      AND e.source_type = 'pos_register_entry'
      AND e.source_id = ev.subject_id
SET ev.dispatched_at = NULL
WHERE ev.event_type = 'pos_register_entry_recorded'
  AND ev.subject_type = 'pos_register_entry'
  AND ev.dispatched_at IS NOT NULL
  AND e.id IS NULL;

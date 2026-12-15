-- The journal keeps three decimal places, so a currency with three, such as
-- the Kuwaiti dinar, posts exactly. Precision grows to 18 so the integer part
-- keeps the room it had at two places. Two place amounts keep their value.
-- Register facts the previous journal held are replayed by the new worker
-- (finance.journal.replay_held_register_facts), not here: a release migrates
-- before it replaces the worker, so a replay from here would reach the old one.
ALTER TABLE finance_journal_lines
    MODIFY debit DECIMAL(18,3) DEFAULT '0.000',
    MODIFY credit DECIMAL(18,3) DEFAULT '0.000';


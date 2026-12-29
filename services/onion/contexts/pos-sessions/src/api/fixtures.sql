CREATE TEMPORARY TABLE fixture LIKE pos_locations;
ALTER TABLE fixture RENAME TO pos_locations;
CREATE TEMPORARY TABLE fixture LIKE pos_sessions;
ALTER TABLE fixture RENAME TO pos_sessions;
CREATE TEMPORARY TABLE fixture LIKE pos_session_close_counts;
ALTER TABLE fixture RENAME TO pos_session_close_counts;
CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
ALTER TABLE fixture RENAME TO pos_audit_log;
CREATE TEMPORARY TABLE fixture LIKE pos_order_cash_lines;
ALTER TABLE fixture RENAME TO pos_order_cash_lines;
CREATE TEMPORARY TABLE fixture LIKE pos_refunds;
ALTER TABLE fixture RENAME TO pos_refunds;
CREATE TEMPORARY TABLE fixture LIKE pos_cash_movements;
ALTER TABLE fixture RENAME TO pos_cash_movements;
CREATE TEMPORARY TABLE fixture LIKE pos_terminals;
ALTER TABLE fixture RENAME TO pos_terminals;
CREATE TEMPORARY TABLE fixture LIKE pos_member_locations;
ALTER TABLE fixture RENAME TO pos_member_locations;

-- MySQL temporary tables cannot copy the orders full text index.
CREATE TEMPORARY TABLE pos_orders AS SELECT * FROM pos_orders AS src WHERE FALSE;

CREATE TEMPORARY TABLE fixture LIKE businesses;
ALTER TABLE fixture RENAME TO businesses;
CREATE TEMPORARY TABLE fixture LIKE pos_locations;
ALTER TABLE fixture RENAME TO pos_locations;
CREATE TEMPORARY TABLE fixture LIKE pos_terminals;
ALTER TABLE fixture RENAME TO pos_terminals;
CREATE TEMPORARY TABLE fixture LIKE pos_sessions;
ALTER TABLE fixture RENAME TO pos_sessions;
CREATE TEMPORARY TABLE fixture LIKE pos_cash_movements;
ALTER TABLE fixture RENAME TO pos_cash_movements;
CREATE TEMPORARY TABLE fixture LIKE pos_outbox;
ALTER TABLE fixture RENAME TO pos_outbox;

CREATE TEMPORARY TABLE fixture LIKE feature_flags;
ALTER TABLE fixture RENAME TO feature_flags;
CREATE TEMPORARY TABLE fixture LIKE feature_rules;
ALTER TABLE fixture RENAME TO feature_rules;
INSERT INTO feature_flags (feature_key,enabled,rollout_percentage) VALUES ('app.pos.register',1,100);

INSERT INTO businesses (id,name,owner_id) VALUES (1,'North',7),(2,'South',8);
INSERT INTO pos_locations (id,business_id,owner_id,name,currency)
VALUES (2,1,7,'Market','USD'),(3,1,7,'Mall','USD'),(4,2,8,'Station','USD');
INSERT INTO pos_terminals (id,business_id,branch_id,name)
VALUES (12,1,2,'Market'),(13,1,3,'Mall'),(14,2,4,'Station');
INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status)
VALUES (22,1,7,7,2,'open'),(23,1,7,7,3,'open'),(24,2,8,7,4,'open'),
       (25,1,7,7,NULL,'open'),(26,1,7,8,2,'open'),(27,1,7,7,2,'closed');

CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
ALTER TABLE fixture RENAME TO pos_audit_log;

CREATE TABLE finance_invoices(id BIGINT PRIMARY KEY,business_id BIGINT,customer_id BIGINT,invoice_number TEXT,issue_date DATE,created_at TIMESTAMP,currency CHAR(3),status VARCHAR(30),source_type TEXT,source_id BIGINT,total DECIMAL(15,2),amount_due DECIMAL(15,2));
CREATE TABLE finance_payments(id BIGINT,business_id BIGINT,invoice_id BIGINT,reference TEXT,method TEXT,payment_date DATE,amount DECIMAL(15,2),created_at TIMESTAMP);
CREATE TABLE pos_orders(id BIGINT,business_id BIGINT,order_number TEXT);
CREATE TABLE pos_cash_movements(id BIGINT,business_id BIGINT,occurred_at DATETIME,type TEXT,payment_method TEXT);
CREATE TABLE pos_store_credit_transactions(id BIGINT,business_id BIGINT,customer_id BIGINT,type TEXT,currency CHAR(3),amount DECIMAL(19,3),client_ref TEXT,created_at TIMESTAMP,register_entry_id BIGINT,order_id BIGINT);
CREATE TABLE pos_store_credit(business_id BIGINT,customer_id BIGINT,currency CHAR(3),balance DECIMAL(19,3));
INSERT INTO finance_invoices VALUES(2,1,7,'INV','2026-01-01',NOW(),'USD','paid',NULL,NULL,5,0),(3,2,7,'OTHER','2026-01-01',NOW(),'USD','sent',NULL,NULL,80,80);
INSERT INTO finance_payments VALUES(4,1,2,'pos-register-9','cash','2026-01-05',5,NOW());
INSERT INTO pos_cash_movements VALUES(9,1,'2026-01-05 12:00:00','customer_payment','cash');
INSERT INTO pos_store_credit_transactions VALUES(1,1,7,'deposit','USD',1.25,'pos-register-9','2026-01-06 04:00:00',9,NULL);
INSERT INTO pos_store_credit VALUES(1,7,'USD',1.25),(2,7,'USD',99);
ALTER TABLE pos_store_credit ADD id BIGINT PRIMARY KEY AUTO_INCREMENT, ADD UNIQUE(business_id,customer_id,currency);
ALTER TABLE pos_store_credit_transactions MODIFY id BIGINT AUTO_INCREMENT PRIMARY KEY, ADD balance_after DECIMAL(19,3),
    ADD location_id BIGINT, ADD reverses_id BIGINT, ADD created_by BIGINT, ADD note TEXT,
    MODIFY client_ref VARCHAR(64), ADD UNIQUE(business_id,client_ref), MODIFY created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP;
CREATE TABLE crm_customers(id BIGINT,business_id BIGINT,PRIMARY KEY(business_id,id));
INSERT INTO crm_customers VALUES(8,1);
ALTER TABLE pos_cash_movements ADD branch_id BIGINT, ADD customer_id BIGINT, ADD recorded_by_user_id BIGINT,
    ADD currency CHAR(3), ADD amount DECIMAL(19,3), ADD created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP;
ALTER TABLE finance_invoices ADD amount_paid DECIMAL(15,2) DEFAULT 0, ADD due_date DATE, ADD paid_date DATE;
ALTER TABLE finance_payments MODIFY id BIGINT AUTO_INCREMENT PRIMARY KEY, ADD owner_id BIGINT,
    ADD currency CHAR(3), ADD notes TEXT, MODIFY created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, ADD location_id BIGINT;
CREATE TABLE feature_flags(feature_key VARCHAR(120),enabled BOOL,rollout_percentage INT);
CREATE TABLE finance_customer_payments(business_id BIGINT,customer_id BIGINT,reference VARCHAR(255),amount DECIMAL(15,2),currency CHAR(3),method VARCHAR(30),UNIQUE(business_id,reference));
INSERT INTO finance_invoices(id,business_id,customer_id,invoice_number,issue_date,currency,status,total,amount_due,due_date)
VALUES(11,1,8,'A','2026-01-02','USD','sent',3,3,'2026-01-04'),(12,1,8,'B','2026-01-01','USD','sent',5,5,'2026-01-03');
INSERT INTO pos_cash_movements(id,business_id,occurred_at,type,payment_method,branch_id,customer_id,recorded_by_user_id,currency,amount)
VALUES(12,1,'2026-01-05','customer_payment','cash',1,8,4,'USD',6),(13,1,'2026-01-06','customer_payment','card',1,8,4,'USD',4);

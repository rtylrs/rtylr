CREATE TABLE businesses(id BIGINT,currency VARCHAR(3),timezone TEXT);
INSERT INTO businesses VALUES(1,'USD','UTC');
CREATE TABLE pos_locations(business_id BIGINT,id BIGINT,currency VARCHAR(3),name TEXT);
INSERT INTO pos_locations VALUES(1,2,'USD','Test');
CREATE TABLE pos_sessions(id BIGINT,business_id BIGINT,staff_id BIGINT,status TEXT,location_id BIGINT);
INSERT INTO pos_sessions VALUES(5,1,3,'open',2);
CREATE TABLE business_currency_settings(business_id BIGINT,register_rate_gap_percent DECIMAL(5,2));
CREATE TABLE business_currencies(id BIGINT,business_id BIGINT,code CHAR(3),removed_at DATETIME,position INT);
CREATE TABLE business_exchange_rates(business_id BIGINT,code CHAR(3),manual_rate DECIMAL(24,10),auto_rate DECIMAL(24,10));
CREATE TABLE feature_flags(feature_key TEXT,enabled BOOLEAN,rollout_percentage INT);
INSERT INTO feature_flags VALUES('app.pos.register',TRUE,0);
CREATE TABLE feature_rules(id BIGINT,feature_key TEXT,priority INT,enabled BOOLEAN,rollout_percentage INT);
INSERT INTO feature_rules VALUES(1,'app.pos.register',1,TRUE,100);
CREATE TABLE feature_rule_conditions(rule_id BIGINT,attribute TEXT,operator TEXT,value TEXT);
INSERT INTO feature_rule_conditions VALUES(1,'business_id','eq','1');
CREATE TABLE pos_cash_movements(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,branch_id BIGINT,terminal_id BIGINT,session_id BIGINT,employee_id BIGINT,
    recorded_by_user_id BIGINT,pos_user_id BIGINT,client_entry_id VARCHAR(64),swap_key VARCHAR(64),type VARCHAR(32),amount DECIMAL(19,3),currency CHAR(3),
    exchange_rate DECIMAL(24,10),server_exchange_rate DECIMAL(24,10),rate_flag TEXT,base_amount DECIMAL(19,3),base_currency CHAR(3),payment_method TEXT,category_id BIGINT,supplier_id BIGINT,
    from_place TEXT,from_place_id BIGINT,to_place TEXT,to_place_id BIGINT,customer_id BIGINT,reference_number TEXT,receipt_name TEXT,attachment_url TEXT,
    description TEXT,reason TEXT,note TEXT,review_status TEXT,approved_by BIGINT,occurred_at DATETIME,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,void_of_id BIGINT,UNIQUE(business_id,void_of_id),UNIQUE(business_id,client_entry_id),UNIQUE(business_id,swap_key,type));
CREATE TABLE pos_register_entry_links(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,entry_id BIGINT,kind VARCHAR(40),record_id BIGINT,UNIQUE(business_id,entry_id,kind,record_id));
CREATE TABLE pos_outbox(business_id BIGINT,event_type TEXT,subject_type TEXT,subject_id BIGINT,payload JSON,dedupe_key VARCHAR(191),occurred_at TIMESTAMP,UNIQUE(business_id,dedupe_key));
CREATE TABLE pos_audit_log(id BIGINT PRIMARY KEY AUTO_INCREMENT,business_id BIGINT,branch_id BIGINT,terminal_id BIGINT,session_id BIGINT,employee_id BIGINT,
    pos_user_id BIGINT,recorded_by_user_id BIGINT,action TEXT,entity_type TEXT,entity_id BIGINT,details JSON,reason TEXT,note TEXT,before_state JSON,after_state JSON,corrects_id BIGINT,history_key VARCHAR(191),UNIQUE(business_id,history_key));
CREATE TABLE erp_suppliers(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,name VARCHAR(255),phone VARCHAR(50),is_active BOOLEAN DEFAULT TRUE);

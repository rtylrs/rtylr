INSERT INTO pos_sessions(id,owner_id,business_id,staff_id,location_id,status,opening_cash,closing_cash,expected_cash,cash_difference,total_sales,total_refunds) VALUES
  (1,1,1,1,4,'closed',99999999.99,99999999.99,99999999.98,0.01,99999999.99,-0.01),
  (2,2,2,1,5,'open',NULL,NULL,NULL,NULL,0,NULL);
INSERT INTO pos_order_payments(id,order_id,method,amount) VALUES (1,1,'cash',99999999.99),(2,2,'store_credit',0.01);
INSERT INTO pos_refunds(id,owner_id,business_id,order_id,amount) VALUES (1,1,1,1,99999999.99),(2,2,2,2,0.01);

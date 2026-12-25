INSERT INTO pos_orders(id,owner_id,business_id,order_number,status,customer_name,subtotal,discount_amount,tax_amount,total,amount_paid,change_due,cash_amount,tip_amount) VALUES
  (1,1,1,'ORD-1','paid','Zoë',99999999.99,0.01,0,99999999.98,99999999.99,0.01,99999999.99,0.05),
  (2,2,2,'ORD-1','pending',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL);
INSERT INTO pos_order_items(id,order_id,name,unit_price,discount_amount,total,modifiers) VALUES
  (1,1,'Line',99999999.99,0.01,99999999.98,'[{"name":"Oat"}]'),(2,2,'Line',0.01,NULL,-0.01,NULL);
INSERT INTO crm_customers(id,owner_id,business_id,first_name,total_spent) VALUES (1,1,1,'Zoë',99999999.99),(2,2,2,'Other',NULL);

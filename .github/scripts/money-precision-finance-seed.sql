INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,currency,subtotal,discount_value,discount_amount,tax_amount,total,amount_paid,amount_due) VALUES
  (1,1,1,'INV-1','Zoë','partial','2026-01-01','2026-01-31','LBP',99999999.99,0,0,0,99999999.99,0.01,99999999.98),
  (2,2,2,'INV-1','Other','paid','2026-01-01','2026-01-31','USD',NULL,NULL,1.50,0.05,NULL,NULL,NULL);
INSERT INTO finance_invoice_items(id,invoice_id,description,unit_price,total) VALUES (1,1,'Line',99999999.99,99999999.99),(2,2,'Line',0.01,-0.01);
INSERT INTO finance_payments(id,owner_id,business_id,invoice_id,amount,payment_date,method) VALUES (1,1,1,1,0.01,'2026-01-02','whish'),(2,2,2,2,99999999.99,'2026-01-02','cash');
INSERT INTO finance_customer_payments(id,business_id,customer_id,reference,amount,currency,method) VALUES (1,1,8,'till-1',99999999.99,'LBP','cash'),(2,2,8,'till-1',0.01,'USD','card');

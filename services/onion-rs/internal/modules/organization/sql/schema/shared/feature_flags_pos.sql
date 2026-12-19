-- The POS Register and the Dash pages it needs (T-1105) ship switched off. An
-- admin turns the flag on per business with a rule on business_id. A re-run
-- only refreshes the description, so it never undoes an admin's choice.
INSERT INTO feature_flags (feature_key, description, enabled, rollout_percentage, variant_on, variant_off)
VALUES
  ('app.pos.register', 'POS: the Register, its History, and the Dash currencies and exchange rates page.', FALSE, 0, 'true', 'false')
ON DUPLICATE KEY UPDATE description = VALUES(description);

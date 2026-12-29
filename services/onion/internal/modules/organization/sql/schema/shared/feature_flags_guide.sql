INSERT INTO feature_flags (feature_key, description, enabled, rollout_percentage, variant_on, variant_off)
VALUES ('app.guide.allAreas', 'Show in-app guide markers beyond Account.', FALSE, 0, 'true', 'false')
ON DUPLICATE KEY UPDATE description = VALUES(description);

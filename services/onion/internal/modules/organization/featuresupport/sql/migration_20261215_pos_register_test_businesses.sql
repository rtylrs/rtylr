-- Turn the POS Register flag on for its two test businesses only: Voxire
-- (business 1) and Two Shots Coffee (business 10), as each phase lands
-- (T-1105). Every other business stays off: no rule matches it, and the
-- flag's own rollout stays at 0.
--
-- Safe to re-run: the rule and its condition are added only when missing, and
-- the master switch is only ever set on. An admin who later edits or removes
-- the rule keeps that choice, since this file runs once.

INSERT INTO feature_rules (feature_key, priority, description, variant, rollout_percentage, enabled)
SELECT 'app.pos.register', 10, 'POS Register test businesses: Voxire and Two Shots Coffee', 'true', 100, TRUE
FROM DUAL
WHERE NOT EXISTS (
    SELECT 1 FROM feature_rules
    WHERE feature_key = 'app.pos.register'
      AND description = 'POS Register test businesses: Voxire and Two Shots Coffee'
);

INSERT INTO feature_rule_conditions (rule_id, attribute, operator, value)
SELECT r.id, 'business_id', 'in', '1,10'
FROM feature_rules r
WHERE r.feature_key = 'app.pos.register'
  AND r.description = 'POS Register test businesses: Voxire and Two Shots Coffee'
  AND NOT EXISTS (SELECT 1 FROM feature_rule_conditions c WHERE c.rule_id = r.id);

UPDATE feature_flags
SET enabled = TRUE
WHERE feature_key = 'app.pos.register' AND rollout_percentage = 0;

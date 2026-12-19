-- Turn the POS Register flag on for its two test businesses only: Voxire
-- (business 1) and Two Shots Coffee (business 10), as each phase lands
-- (T-1105). Every other business stays off: no rule matches it, and the
-- flag's own rollout stays at 0.
--
-- One transaction: a rule with no conditions matches every business, so the
-- rule must never be left behind without its condition.
--
-- The master switch turns on only when this rule is the flag's sole rule and
-- no per-user target exists. An admin may have added others through the
-- console; switching the flag on would activate those too, so in that case
-- the switch is left alone for the admin to decide.
--
-- Safe to re-run: the rule and its condition are added only when missing, and
-- the switch is only ever set on. This file runs once, so an admin's later
-- change to the rule is never undone.

START TRANSACTION;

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
WHERE feature_key = 'app.pos.register'
  AND rollout_percentage = 0
  AND NOT EXISTS (
      SELECT 1 FROM feature_rules r
      WHERE r.feature_key = 'app.pos.register'
        AND r.description <> 'POS Register test businesses: Voxire and Two Shots Coffee'
  )
  AND NOT EXISTS (SELECT 1 FROM feature_targets t WHERE t.feature_key = 'app.pos.register')
  AND EXISTS (
      SELECT 1 FROM feature_rules r
      JOIN feature_rule_conditions c ON c.rule_id = r.id
      WHERE r.feature_key = 'app.pos.register'
        AND r.description = 'POS Register test businesses: Voxire and Two Shots Coffee'
        AND c.attribute = 'business_id' AND c.operator = 'in' AND c.value = '1,10'
  );

COMMIT;

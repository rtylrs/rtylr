-- Flow features that ship switched off (T-338, T-377, T-378, T-382). An admin
-- turns each on per business or user with targets and rules. A re-run only
-- refreshes the description, so it never undoes an admin's choice.
INSERT INTO feature_flags (feature_key, description, enabled, rollout_percentage, variant_on, variant_off)
VALUES
  ('app.flow.labelCreate', 'Flow: create labels from the task panel and New task form, and manage them in Project Settings.', FALSE, 0, 'true', 'false'),
  ('app.flow.previews', 'Flow: store GitHub deployments and hosting-bot preview links, and show Open preview on tasks.', FALSE, 0, 'true', 'false'),
  ('app.flow.releases', 'Flow: record releases from production deploys and GitHub releases, Mark released, and the Releases view.', FALSE, 0, 'true', 'false'),
  ('app.flow.changelog', 'Flow: generate, edit and save release changelogs.', FALSE, 0, 'true', 'false')
ON DUPLICATE KEY UPDATE description = VALUES(description);

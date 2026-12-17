-- `recruit:jobs:create` writes job postings as drafts: create one, and change it
-- and its application questions until it is live. `recruit:jobs:manage` still
-- covers everything else about postings, archiving and the careers site's
-- branding and sections included, and `recruit:jobs:publish` puts one live.
--
-- A Recruiter drafts. A Recruit Manager runs postings from draft to archive.
-- Built-in roles only: a role a business made keeps exactly what it was given,
-- and one that holds manage can do all it could before. Safe to run again.
INSERT INTO authorization_permission_catalog
    (permission_key, app_id, action, is_sensitive, is_high_risk)
VALUES
    ('recruit:jobs:create', 'recruit', 'create', FALSE, FALSE)
ON DUPLICATE KEY UPDATE
    app_id = VALUES(app_id),
    action = VALUES(action),
    is_sensitive = VALUES(is_sensitive),
    is_high_risk = VALUES(is_high_risk);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, 'recruit:jobs:create'
FROM authorization_roles r
WHERE r.business_id = 0
  AND r.app_id = 'recruit'
  AND r.is_system = TRUE
  AND r.role_key IN ('recruit.recruiter', 'recruit.manager', 'recruit.admin')
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

INSERT INTO authorization_role_permissions (role_id, permission_key)
SELECT r.id, p.permission_key
FROM authorization_roles r
JOIN authorization_permission_catalog p
  ON p.permission_key IN ('recruit:jobs:manage', 'recruit:jobs:publish')
WHERE r.business_id = 0
  AND r.app_id = 'recruit'
  AND r.is_system = TRUE
  AND r.role_key = 'recruit.manager'
ON DUPLICATE KEY UPDATE permission_key = VALUES(permission_key);

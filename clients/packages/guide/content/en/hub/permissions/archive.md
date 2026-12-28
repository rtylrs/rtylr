---
title: Archive a permission profile
summary: Archiving revokes active and pending assignments of this profile.
sources:
  - clients/app/src/features/permissions/Roles.tsx
  - clients/app/src/features/permissions/PermissionChecklist.tsx
  - services/onion/contexts/hub-admin/src/permission/api.rs
  - services/onion/contexts/hub-admin/src/permission/service.rs
  - services/onion/contexts/hub-admin/src/permission/repo.rs
---

Check who depends on the profile before you archive it. Archiving takes it out of the active list and revokes its current and pending assignments in this business. People may still have the same permissions through another profile. Arrange replacement access first if they need to keep working.

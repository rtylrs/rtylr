---
title: Permission profiles
summary: A profile groups permissions for one app so you can assign them together.
sections:
  - application
  - checklist
  - archive
sources:
  - clients/app/src/features/permissions/Roles.tsx
  - clients/app/src/features/permissions/PermissionChecklist.tsx
  - services/onion/contexts/hub-admin/src/permission/api.rs
  - services/onion/contexts/hub-admin/src/permission/service.rs
  - services/onion/contexts/hub-admin/src/permission/repo.rs
---

Use a profile for a set of actions that several people need in the same app. Check the app and the permission list before choosing a profile. Editing a shared profile can affect everyone assigned to it, so review the member count first.

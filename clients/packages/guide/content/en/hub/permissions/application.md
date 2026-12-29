---
title: Profile application
summary: Changing the app clears the permission choices in this form.
sources:
  - clients/app/src/features/permissions/Roles.tsx
  - clients/app/src/features/permissions/PermissionChecklist.tsx
  - services/onion/contexts/hub-admin/src/permission/api.rs
  - services/onion/contexts/hub-admin/src/permission/service.rs
  - services/onion/contexts/hub-admin/src/permission/repo.rs
---

Choose the application before selecting permissions. The checklist shows permissions for that app only. If you switch applications while creating a profile, your previous selections are cleared. Create separate profiles if a person needs permissions in more than one application.

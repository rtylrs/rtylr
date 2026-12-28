---
title: Permission profiles
summary: Choose the actions a member can take in each selected app.
sources:
  - clients/app/src/features/team/InviteUser.tsx
  - clients/app/src/features/team/PermissionProfilePicker.tsx
  - clients/app/src/features/team/authorizationDraft.ts
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/pos-access/src/api.rs
  - clients/app/src/shared/hooks/queries/usePOSAccess.ts
  - services/onion/contexts/hub-admin/src/team/api.rs
  - services/onion/contexts/hub-admin/src/team/service.rs
  - services/onion/contexts/hub-admin/src/team/repo.rs
  - services/onion/contexts/hub-admin/src/authorization.rs
  - clients/app/src/shared/hooks/queries/useTeam.ts
  - services/onion/internal/modules/organization/sql/schema/shared/zz_authorization.sql
---

Choose profiles for each app and check which permissions the member already gets through groups. If you select HR directly for this member without choosing an HR profile, the member gets the built-in Employee profile when it is active and available.

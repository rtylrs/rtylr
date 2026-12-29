---
title: Group permission profiles
summary: Choose the permissions this group grants in each licensed app.
sources:
  - clients/app/src/features/team/Groups.tsx
  - clients/app/src/features/team/NewGroupDialog.tsx
  - clients/app/src/features/team/GroupForm.tsx
  - clients/app/src/features/team/GroupDetail.tsx
  - clients/app/src/features/team/authorizationDraft.ts
  - services/onion/contexts/hub-admin/src/team/api.rs
  - services/onion/contexts/hub-admin/src/team/service.rs
  - services/onion/contexts/hub-admin/src/team/repo.rs
  - services/onion/contexts/hub-admin/src/authorization.rs
  - clients/app/src/shared/hooks/queries/useTeam.ts
  - services/onion/internal/modules/organization/sql/schema/shared/zz_authorization.sql
---

Choose active profiles that suit every member of the group. If the group has an HR license and you choose no HR profile, saving adds the built-in Employee profile when it is active and available.

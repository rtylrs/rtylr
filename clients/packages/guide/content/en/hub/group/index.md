---
title: Group details
summary: Review shared app settings and the people they affect.
sections:
  - license
  - profiles
  - members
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
---

Check the group’s licenses and permission profiles together with its member list. Save changes to the group settings when they are ready. Adding or removing people uses separate controls, so review the shared settings before you change who belongs to the group.

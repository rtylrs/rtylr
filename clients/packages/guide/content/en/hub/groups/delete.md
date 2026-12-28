---
title: Delete a group
summary: Deleting a group removes its memberships and the access it provides.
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

Check the member list before deleting the group. People lose access they received from this group, but they can still have access through other groups or individual assignments. If only one person should leave, open the group and remove that person instead.

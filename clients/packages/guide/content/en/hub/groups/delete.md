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
  - clients/app/src/features/team/MemberDetail.tsx
---

Check who depends on this group before deleting it. Members keep access granted individually or through other groups. The group page shows up to 500 members. If someone is missing, open their member details. If the group appears there and you can manage it, you can remove them there.

---
title: Group members
summary: Adding someone to a group can give them access to several apps.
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

Check the group’s app settings before adding members. Only active members can be added. For large groups the picker may still list someone whose membership has not loaded. Select the people you need and confirm the selection. Removing someone from the member list updates their membership directly, independently of saving the group’s settings.

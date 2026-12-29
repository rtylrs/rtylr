---
title: Group membership
summary: A group can give the new member access in addition to individual choices.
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
---

Choose a group if the person needs the licenses and permissions shared by its members. This choice is optional. Leaving it empty lets you send the invitation without adding the person to a group. On a multiple invitation, the same choice applies to everyone listed.

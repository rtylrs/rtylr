---
title: Individual app access
summary: Choose licenses and profiles separately from access granted by groups.
sources:
  - clients/app/src/features/team/MemberDetail.tsx
  - clients/app/src/features/team/PendingInvitation.tsx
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

An app license and the permissions to work in that app are separate choices. Select the apps this person needs and choose the appropriate profiles for each. An app badge can reflect a license received through a group, even if you did not select that license individually.

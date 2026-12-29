---
title: Effective access
summary: See the result of combining licenses, permission profiles and groups.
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

Use this section to check which apps the person can access. The sources help explain how access was granted. The permission and scope counts show how many apply, without listing every action. If no active app access appears, check licenses and profiles as well as group membership.

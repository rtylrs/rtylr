---
title: Change member type
summary: Changing someone’s member type can affect access across apps.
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

Administrators have broad access across the apps included in the business plan. When changing an administrator to a member, review the apps and permission profiles the person will need. When changing a member to an administrator, the form submits no individual app or profile choices.

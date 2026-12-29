---
title: Member details
summary: Check one person’s access to this business and where it comes from.
sections:
  - resend
  - member-type
  - profiles
  - locations
  - effective-access
  - groups
  - deactivate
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

Check the person’s name and email before changing access. If an invitation is still pending, the person has not yet accepted it. For a member with access, compare their individual settings with the groups they belong to. A group can explain access you did not assign directly.

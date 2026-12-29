---
title: Send a new invitation
summary: A new invitation replaces the previous invitation link.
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

If the invitation is still pending, check the email address before sending another one. Ask the person to use the newest email because the new link replaces the old one. Sending a new invitation does not accept it on the person’s behalf.

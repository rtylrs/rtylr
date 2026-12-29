---
title: Invite team members
summary: Choose how someone joins this business and what they can access.
sections:
  - method
  - member-type
  - licenses
  - locations
  - profiles
  - seat-cost
  - group
  - bulk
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

Use the single invitation form when you want to review one person’s details or set credentials yourself. For several people who need the same access, use the multiple member form. Separate the invitations if they need different apps, permission profiles or groups.

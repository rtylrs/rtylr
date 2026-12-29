---
title: Deactivate members
summary: Deactivation removes access to this business and its groups.
sources:
  - clients/app/src/features/team/Team.tsx
  - clients/app/src/features/team/MemberDetail.tsx
  - clients/app/src/shared/components/SeatSavingsNote.tsx
  - clients/app/src/shared/hooks/queries/useSubscription.ts
  - services/onion/contexts/hub-admin/src/team/api.rs
  - services/onion/contexts/hub-admin/src/team/service.rs
  - services/onion/contexts/hub-admin/src/team/repo.rs
  - services/onion/contexts/hub-admin/src/authorization.rs
  - clients/app/src/shared/hooks/queries/useTeam.ts
---

Deactivation revokes the person’s app licenses and permission assignments for this business and removes them from its groups. A single confirmation may show estimated seat savings. For a selection, owners are skipped and members are processed one at a time. If an error interrupts the operation, check who is still active before trying again.

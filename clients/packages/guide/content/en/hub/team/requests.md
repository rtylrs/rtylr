---
title: Access requests
summary: Check the person and the requested app before granting access.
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

Granting an active member’s request adds the app license if needed. If the person is inactive, the request closes without granting access. You do not choose a profile here. Open the member’s details to check access sources and counts of permissions and scopes.

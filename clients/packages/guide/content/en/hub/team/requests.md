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

Approval adds a missing license for an active member. An inactive member’s request closes without a grant. A regular member also needs a permission profile to open the app. Check individual profiles in the member’s details and group profiles on the Groups page. A new HR license can add the built-in Employee profile automatically.

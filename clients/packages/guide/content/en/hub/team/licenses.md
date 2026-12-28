---
title: App licenses
summary: The app badges show licenses. Check permissions separately.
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

A license tells you which app is assigned to the person. It does not tell you which actions they can take there. Open the member’s details to check their effective access, including access sources and the number of permissions and scopes. Only licensed apps the member can access appear there. If an app is missing, check its license and permission profiles. Member type is shown separately.

---
title: App licenses
summary: A badge alone cannot tell you what a member can do.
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

For regular members, badges reflect permission profiles assigned directly or through groups. A license without a profile can leave the app off the list. Open the member’s details to see which apps they can access. If one is missing, check both the license and the profile.

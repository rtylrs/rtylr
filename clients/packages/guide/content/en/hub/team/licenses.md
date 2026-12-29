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
  - services/onion/crates/platform/src/authorization.rs
---

For regular members, badges show licensed apps with a permission profile assigned directly or through a group. A license without a profile can leave the app off the list. Open the member’s details to see which apps they can access. If one is missing, check both the license and the profile.

---
title: Add to a group
summary: The selected members can gain access through the group.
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

Choose the group that should include the selected people. Check the count in the dialog first because the selection can include people on other pages. Only active members are added. Review the group’s licenses and permission profiles if you are unsure what access membership will give them.

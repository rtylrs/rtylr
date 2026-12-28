---
title: Team
summary: Find a teammate and check their status and app licenses.
sections:
  - requests
  - licenses
  - selection
  - add-group
  - deactivate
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

Search the list or narrow it by member type and status. Open a person’s name to see their details. To work with several people, use the checkboxes instead. Check the selected count before taking action, especially if you have changed pages or filters.

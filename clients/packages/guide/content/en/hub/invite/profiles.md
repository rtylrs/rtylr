---
title: Permission profiles
summary: Choose the actions a member can take in each selected app.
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

Select one or more profiles for each app that needs individual permissions. Leaving the profile list empty sends no individual profile for that app. The member may still receive permissions through a group. Review those group assignments before deciding whether to add another profile.

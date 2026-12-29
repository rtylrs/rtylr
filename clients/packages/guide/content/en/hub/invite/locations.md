---
title: POS locations
summary: Assign locations once the member is active.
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
  - services/onion/contexts/pos-access/src/application.rs
  - services/onion/contexts/pos-access/src/infrastructure.rs
  - clients/app/src/features/team/MemberDetail.tsx
  - services/onion/crates/platform/src/auth.rs
  - services/onion/contexts/pos-sessions/src/application.rs
---

Whether you send an invitation or set a temporary password, the locations you select here are not saved while membership is pending. Once the member is active, open their details in Team and save their POS locations. Without an assignment, Team does not limit where the member can use a till. Their POS permissions can still restrict them to specific locations. If you cannot save locations, ask someone who can edit members, manage licenses and manage POS staff across the business.

---
title: POS locations
summary: Assign locations after the person joins.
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
---

Locations selected here are not saved while the invitation is pending. Once the member is active, open their details in Team and save their POS locations. Without an assignment, a member who can operate a till can use it at any active location in this business. If you cannot save locations, ask someone who can edit members, manage licenses and manage POS staff across the business.

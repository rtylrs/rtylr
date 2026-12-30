---
title: Branch and table
summary: Choose the branch first. Changing it clears the table selection.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/qr-codes/QrCode.tsx
  - clients/app/src/features/qr-codes/templates.tsx
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - clients/packages/config/src/publicMenu.ts
  - clients/app/src/modules/public-menu/menuPaths.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/SlugLanding.tsx
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - services/onion/contexts/pos-tables/src/api.rs
  - services/onion/contexts/pos-tables/src/application.rs
  - services/onion/contexts/pos-tables/src/infrastructure.rs
  - services/onion/contexts/pos-locations/src/api.rs
  - services/onion/contexts/pos-locations/src/application.rs
  - services/onion/contexts/pos-locations/src/infrastructure.rs
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

A branch shows its own tables and tables without a location. Without a branch filter you can see all tables. Choose the general menu option to leave out the table. A branch redirect can drop the table. Check the table on the final menu before printing. If it uses the business ID, the branch is left out.

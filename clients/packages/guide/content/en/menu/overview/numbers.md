---
title: Overview figures
summary: The active item count covers the shared catalog. Scans and views cover 30 days.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuOverviewPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/packages/config/src/publicMenu.ts
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
  - services/onion/contexts/pos-register/src/api/menu.rs
  - services/onion/contexts/pos-register/src/infrastructure/menu.rs
---

Scans and views require analytics access. Pending reviews require permission to edit branding. The default view includes all branches for these figures. Pending reviews are counted among the latest 200 reviews returned. A zero can appear while data is loading or unavailable.

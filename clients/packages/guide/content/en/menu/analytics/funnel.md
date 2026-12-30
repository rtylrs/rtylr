---
title: Reading menu activity
summary: These are counts of recorded events. The same person can contribute more than once.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuAnalyticsPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

The branch menu records a scan when a table ID is present and a menu view otherwise. Opening a table link can count as a scan even without a camera. The branch menu also reports additions to the cart. It does not report item views, checkout starts or orders here. Those counts can stay at zero even after sales.

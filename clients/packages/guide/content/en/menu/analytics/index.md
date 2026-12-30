---
title: Menu analytics
summary: Check recorded activity over the last 7, 30 or 90 days.
sections:
  - funnel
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

You need analytics access to see the figures. Choose a branch to count events recorded for that location. The default option includes all locations. A zero can appear while the report loads or when data is unavailable. It can also mean an action was never recorded.

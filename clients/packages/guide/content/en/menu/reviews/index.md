---
title: Menu reviews
summary: The rating averages approved reviews in the loaded list, regardless of the status filter.
sections:
  - publish
  - moderate
  - delete
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuReviewsPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

Choose a branch to see its reviews or use the default view for all branches. Filters apply to the latest 200 results. Pending and hidden reviews do not affect the average. With no approved ratings, the average shows zero.

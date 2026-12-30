---
title: Approve or hide a review
summary: Approval makes a review eligible for public display. Hiding it keeps it for later.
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

Check the text and rating before approving. When reviews are enabled, the public list can show up to 100 approved reviews for the branch and business together. Hiding an approved review removes it from the approved list and from the average here. You can approve it again.

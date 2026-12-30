---
title: Deleting a review
summary: The delete button requests permanent removal immediately.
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

Check the review and branch before choosing delete. There is no second confirmation or undo here. If you only want to take the review off the public menu, hide it so you can revisit it later.

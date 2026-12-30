---
title: Publishing review visibility
summary: This switch saves and publishes the whole selected menu draft immediately.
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

Wait for the selected branch to load and check the draft before using the switch. Switching too soon can overwrite the branch with defaults or another branch’s draft. Those changes can go live at the same time. Saving happens first, so if publication fails check both the draft and the public menu.

---
title: Menu overview
summary: Choose a branch to check its public menu and recent activity.
sections:
  - link
  - numbers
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

The badge uses the publication date of the selected profile. Without permission to edit branding it can show Draft. A branch can use the published default menu. It does not tell you whether every draft change is live. Open the public menu to check what customers can see before sharing it.

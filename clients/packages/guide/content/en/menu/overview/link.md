---
title: Public menu link
summary: Check which branch the address opens before copying it.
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

With a business slug, the link includes the chosen branch when it has a slug. If there is only one branch, its slug can be included automatically. A link based on the business ID does not include a branch.

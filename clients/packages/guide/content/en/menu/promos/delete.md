---
title: Deleting a banner
summary: Confirming deletes the business banner across branches.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuPromosPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/app/src/shared/hooks/queries/useMenu.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

Check the banner name in the confirmation before deleting. A branch selection does not limit this action. Cancel if you only want to stop showing the banner in one location. There is no undo here.

---
title: Banner image
summary: Selecting a file prepares it for upload when you save.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu/Components/CreateBanner.tsx
  - clients/app/src/shared/hooks/queries/useMenu.ts
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
  - clients/app/src/features/menu-app/MenuPromosPage.tsx
---

Use a photo suitable for public viewing. Saving uploads it before creating the banner. An error can appear after the upload or even after the banner was created. An empty list can also mean banners are still loading or could not load. Verify whether the banner exists before saving again to avoid duplicates.

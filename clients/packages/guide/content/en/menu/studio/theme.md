---
title: Starting from a theme
summary: Choosing a theme changes several design settings at once.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/design/Design.tsx
  - clients/app/src/shared/stores/layoutPresetsStore.ts
  - clients/packages/menu/src/theme.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/screens/Public/PosMenu/PosMenu.tsx
  - clients/packages/menu/src/pages/GalleryPage/index.tsx
  - clients/packages/menu/src/components/MenuItem/index.tsx
  - clients/packages/menu/src/components/MenuItem/MenuItem.module.scss
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

A theme can replace colors or other settings you already adjusted. It may also change the preview language. The language you preview does not set the customer default. Check the result in each language before saving and publishing.

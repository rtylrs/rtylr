---
title: Item layout
summary: Changing the layout also changes the position of item images.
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

Grid puts the image above the item. List puts it beside the text. The side can depend on reading direction. Minimal hides images, image controls and the cart, even when ordering is enabled. Check the description and badge options as well. Hiding details in the design does not delete them from the product.

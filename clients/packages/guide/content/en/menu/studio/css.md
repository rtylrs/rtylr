---
title: Custom CSS
summary: Use CSS rules for the menu and check the published result as well as the preview.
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

Start with .rtylr-menu-root for the menu container. Saving checks the rules and scopes selectors to the menu. Keep the trimmed CSS within 32,768 bytes. Escape sequences are rejected. Check the public menu after publication because the saved rules can differ from the preview.

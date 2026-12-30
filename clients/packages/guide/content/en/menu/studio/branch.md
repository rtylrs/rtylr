---
title: Copying a branch menu
summary: Copy replaces the selected destination’s draft, item settings, currencies and translations immediately.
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

Check both selections. Leaving “Copy from branch” selected uses “Default brand” as the source. The business default can also be a destination. Copy uses the saved source draft and replaces CSS, language settings and default currency without confirmation. Copy removes existing destination entries and brings over up to 1,000 item overrides, 50 currencies and 5,000 translations. An empty source can clear these entries. Changes to prices and visibility can affect customers before design publication. There is no undo here.

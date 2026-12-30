---
title: Saved designs
summary: A preset lets you reuse a design. Applying one changes your draft.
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

Save your work first. Adding a named preset stores the draft configuration for the business. It does not capture the latest edits in the separate CSS field. Saving the draft also updates the active local preset. Applying or removing a local preset can replace unsaved changes. Deleting a business preset removes it for other team members too. There is no confirmation here.

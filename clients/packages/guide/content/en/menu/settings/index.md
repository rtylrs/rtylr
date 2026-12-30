---
title: Menu settings
summary: Choose the branch first and wait for its settings to load.
sections:
  - search
  - ordering
  - table
  - capture
  - currency
  - languages
  - translate
  - payment
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuSettingsPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/app/src/modules/public-menu/features/cart/Checkout.tsx
  - clients/packages/menu/src/theme.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
  - services/onion/contexts/pos-orders/src/application/checkout.rs
  - services/onion/contexts/pos-orders/src/infrastructure/checkout.rs
---

Check the branch again before saving. Publish the design to change the ordering, table and payment options on the public menu. Currency changes and automatic translation have separate actions that can affect customers without publishing the design.

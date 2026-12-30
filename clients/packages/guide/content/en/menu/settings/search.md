---
title: Search and dietary filters
summary: Changing search also changes dietary filters.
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

Turning search on enables both search and dietary filters in the draft. Turning it off disables both. Customers only see the dietary filter control when there are dietary options to choose from. Check the published menu with items that have dietary information.

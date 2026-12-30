---
title: Payment destination
summary: Choose whether customers should leave the menu for another site after placing an order.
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

Use a full address beginning with https:// for a payment page you trust. The published address opens after order creation without automatically adding the order number or amount. A redirect does not mean payment succeeded. POS mode does not request this redirect. Check payment separately before treating an order as paid.

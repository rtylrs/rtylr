---
title: Menu languages
summary: The first language in the selected list is saved as the default.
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

The default follows selection order, not the fixed order of buttons. Keep at least one language. Saving can change the language on a published menu. Removing and selecting a language again moves it to the end. Enabling a language does not translate the menu. Check the public menu after saving, especially if customers already use this menu.

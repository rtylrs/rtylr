---
title: Customer contact form
summary: Guests who submit the form can be added to CRM or update an existing customer.
sources:
  - services/onion/crates/platform/src/customers.rs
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

A guest must enter a phone number or email address and check the consent box. The form sends that choice as a marketing opt-in. It checks for a matching email first, then phone. It can reactivate an inactive customer and replace contact details. Turning off the form does not undo earlier submissions. Check the public wording before enabling it.

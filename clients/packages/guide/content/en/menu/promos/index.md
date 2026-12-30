---
title: Promotions
summary: Banners belong to the business. The branch selection affects stamp cards.
sections:
  - banner
  - delete
  - stamps
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu-app/MenuPromosPage.tsx
  - clients/app/src/features/menu-app/useMenuBranchProfile.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/app/src/shared/hooks/queries/useMenu.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/domain.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

Check the selected branch before adding a card. The list shows up to 50 of the oldest matching cards, including shared cards. A new card can be saved even if it does not appear. The default view lists shared cards. Check the list after adding a promotion before trying again.

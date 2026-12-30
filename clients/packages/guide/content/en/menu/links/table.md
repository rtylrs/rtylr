---
title: Table links
summary: A table link includes the table ID and its label.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/qr-codes/QrCodes.tsx
  - clients/packages/config/src/publicMenu.ts
  - clients/app/src/modules/public-menu/menuPaths.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/SlugLanding.tsx
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - services/onion/contexts/pos-tables/src/api.rs
  - services/onion/contexts/pos-tables/src/application.rs
  - services/onion/contexts/pos-tables/src/infrastructure.rs
---

A general link does not include a table. Even a table link can lose the table when the menu redirects to a branch. In the generator, select the branch before the table. Open the final menu and check the table before printing. Check the destination again after renaming or replacing a table because a printed code still contains the old link.

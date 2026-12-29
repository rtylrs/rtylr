---
title: QR code generator
summary: Choose where customers should land, then design and download the code.
sections:
  - branch
  - domain
  - style
  - download
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/qr-codes/QrCode.tsx
  - clients/app/src/features/qr-codes/templates.tsx
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/shared/hooks/queries/useBusiness.ts
  - clients/packages/config/src/publicMenu.ts
  - clients/app/src/modules/public-menu/menuPaths.ts
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/SlugLanding.tsx
  - clients/app/src/modules/public-menu/screens/Public/SlugLanding/LocationMenu.tsx
  - services/onion/contexts/pos-tables/src/api.rs
  - services/onion/contexts/pos-tables/src/application.rs
  - services/onion/contexts/pos-tables/src/infrastructure.rs
  - services/onion/contexts/pos-locations/src/api.rs
  - services/onion/contexts/pos-locations/src/application.rs
  - services/onion/contexts/pos-locations/src/infrastructure.rs
  - services/onion/contexts/hub-admin/src/config/api.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

Open the link first and check that it leads to the right public menu. Changing the destination updates this preview. If you change the link after printing, download a new code and replace the old copies.

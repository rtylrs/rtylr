---
title: Menu address
summary: A verified custom domain can replace the usual menu host.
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

Select the custom domain only if you want customers to use it. Test the link before printing. If that domain stops serving your menu, codes that point to it can stop working.

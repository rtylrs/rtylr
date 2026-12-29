---
title: Banner image
summary: Selecting a file prepares it for upload when you save.
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu/Components/CreateBanner.tsx
  - clients/app/src/shared/hooks/queries/useMenu.ts
  - clients/app/src/modules/public-menu/shared/hooks/usePublicBrandBundle.ts
  - clients/packages/menu/src/layouts/MenuLayoutCore/index.tsx
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

Use a photo suitable for public viewing. The file uploads before the banner is created. If the banner fails to save, the photo may already have uploaded. Check the banner list before trying again.

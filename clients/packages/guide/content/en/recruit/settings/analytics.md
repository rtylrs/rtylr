---
title: Analytics identifiers
summary: Enter identifiers for the public careers site without any script tags.
sources:
  - clients/app/src/modules/recruit/routes.tsx
  - clients/app/src/modules/recruit/router.tsx
  - clients/app/src/modules/recruit/shared/hooks/queries/useAdmin.ts
  - clients/app/src/modules/recruit/shared/lib/clients.ts
  - clients/app/src/modules/recruit/shared/hooks/useRecruitPermission.ts
  - clients/app/src/modules/recruit/features/admin/CustomizationAdmin.tsx
  - clients/app/src/modules/recruit/features/public/ApplyPage.tsx
  - clients/app/src/modules/recruit/shared/lib/seo.ts
  - clients/app/src/modules/recruit/templates/shared/Header.tsx
  - clients/app/src/modules/recruit/shared/lib/html.ts
  - clients/app/src/features/settings/settingsRoutes.tsx
  - services/onion/contexts/recruit-careers/src/api.rs
  - services/onion/contexts/recruit-careers/src/domain.rs
  - services/onion/contexts/recruit-careers/src/application.rs
  - services/onion/contexts/recruit-careers/src/infrastructure.rs
  - services/onion/crates/platform/src/email.rs
---

For Google Analytics, use G- followed by 1 to 29 letters or digits. A Meta Pixel identifier uses 1 to 32 digits. The site checks the format and waits for analytics consent before loading those tools. Saving an identifier alone does not start tracking.

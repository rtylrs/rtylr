---
title: Template and colors
summary: Changing the template and resetting the colors are separate actions.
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

Choose a template to change the layout. Resetting the palette replaces the five colors in the editor with the selected template’s defaults. Note down any custom colors you want to keep before resetting. Review the preview before saving the new palette.

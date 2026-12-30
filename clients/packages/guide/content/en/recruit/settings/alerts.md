---
title: Application notifications
summary: Check both the inbox and the email notification setting.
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

Use a hiring address suitable for public sharing. It appears in public site data and can receive replies to confirmations even with notifications off. Enable email notifications and enter an address to receive new application alerts. Limit inbox access because alerts can include applicant details.

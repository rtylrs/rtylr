---
title: Applicant consent and links
summary: The policy links and the requirement to tick the box are separate settings.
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

Adding a privacy or terms link can show the checkbox on the application form. Turn on the requirement if applicants must tick it before submitting in the browser. This checkbox is separate from a visitor’s choice about site analytics. The application does not store whether the applicant ticked the box. Do not rely on it as a record of consent.

---
title: Publishing a role
summary: Saving a published job puts it on the public careers site.
sources:
  - clients/app/src/modules/recruit/routes.tsx
  - clients/app/src/modules/recruit/router.tsx
  - clients/app/src/modules/recruit/shared/hooks/queries/useAdmin.ts
  - clients/app/src/modules/recruit/shared/lib/clients.ts
  - clients/app/src/modules/recruit/shared/hooks/useRecruitPermission.ts
  - clients/app/src/modules/recruit/features/admin/CareersAdmin.tsx
  - clients/app/src/modules/recruit/features/admin/CareerEditor.tsx
  - clients/app/src/modules/recruit/features/admin/FormFieldsEditor.tsx
  - clients/app/src/modules/recruit/features/public/ApplyPage.tsx
  - clients/app/src/modules/recruit/features/public/CareerDetail.tsx
  - services/onion/contexts/recruit-careers/src/api.rs
  - services/onion/contexts/recruit-careers/src/domain.rs
  - services/onion/contexts/recruit-careers/src/application.rs
  - services/onion/contexts/recruit-careers/src/infrastructure.rs
---

Leave the role unpublished while preparing the application. Publishing requires permission even if you can create drafts. If you have permission to manage live roles, clearing the publication setting and saving takes the listing off the public site while keeping the role active.

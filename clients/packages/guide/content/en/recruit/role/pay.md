---
title: Salary range
summary: Enter yearly amounts in one currency. Published salary ranges are public.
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

Use the currency shown beside the range. The public job page tells search engines these amounts are annual. Amounts cannot be negative. A positive maximum must be at least as high as the minimum.

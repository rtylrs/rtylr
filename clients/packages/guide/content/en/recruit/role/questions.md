---
title: Application questions
summary: Question changes can take effect before you save the rest of the role.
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

You need management access to change questions for a published role. Choose the type and add choices where needed. Text edits save when you leave the field. Changing whether an answer is required sends an update straight away. Closing the job editor does not undo changes already saved.

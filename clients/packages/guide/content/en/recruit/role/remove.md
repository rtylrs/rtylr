---
title: Removing a question
summary: Confirming removal deletes the question from the application form.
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

Check which role you are editing and read the question before confirming. Removal is sent separately from changes to the job description. If you confirm by mistake, closing the editor will not bring the question back. Earlier answers can show the question number instead of its wording.

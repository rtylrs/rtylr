---
title: Company directory in Work
summary: The switch updates the whole business immediately.
sources:
  - clients/app/src/modules/hr/features/settings/Settings.tsx
  - clients/app/src/modules/hr/features/settings/CompanyDirectorySetting.tsx
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrExtras.ts
  - clients/app/src/modules/hr/shared/schemas/settings.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useSetup.ts
  - services/onion/contexts/hr-setup/src/api.rs
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-core/src/application.rs
  - services/onion/contexts/hr-core/src/infrastructure.rs
  - clients/app/src/modules/flow/features/directory/DirectoryScreen.tsx
  - clients/app/src/modules/hr/features/settings/LeavePolicySettings.tsx
  - clients/app/src/modules/hr/features/payroll/Payroll.tsx
---

Turning this on lets people with directory access in Work see colleagues’ names, roles, departments and email addresses. Check who has access before switching it on. You do not need to save the general form for this change.

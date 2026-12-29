---
title: Working hours and overtime
summary: The hours shown here can reset after a reload.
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

You can save Monday or Sunday as the start of the week. The weekly hours and overtime threshold fields here do not change the stored schedule. Both can return to 40 hours when you reload.

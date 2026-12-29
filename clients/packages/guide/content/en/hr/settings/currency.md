---
title: Default HR currency
summary: Check which currency will be saved for the business.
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

The form supports USD, EUR and GBP. If the stored currency is outside this list, the form can show USD. Check before saving, since the selected currency is sent even when you change another field. Payroll uses this setting to display amounts.

---
title: Paid time off
summary: The days entered here do not set leave balances.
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

This form does not save the paid time off allowance. It can show 20 days again when you reload. Check the relevant leave policy for the allowance that applies to that type of leave.

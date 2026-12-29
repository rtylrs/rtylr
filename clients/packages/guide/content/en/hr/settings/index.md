---
title: HR settings
summary: Check the week start and currency before saving.
sections:
  - hours
  - pto
  - currency
  - directory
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

Saving the general form updates HR defaults for this business. Check the week start and currency even if you changed another field. The industry selection is not saved here. The company directory has its own switch that saves separately.

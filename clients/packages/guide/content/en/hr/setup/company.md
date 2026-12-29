---
title: Company details
summary: Check the shared name, time zone and currency.
sources:
  - clients/app/src/modules/hr/features/setup-wizard/SetupWizard.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useSetup.ts
  - clients/app/src/modules/hr/shared/schemas/wizardSchemas.ts
  - services/onion/contexts/hr-setup/src/api.rs
  - services/onion/contexts/hr-setup/src/application.rs
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/hr/features/setup-wizard/steps/CompanyProfileStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/steps/WorkScheduleStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/steps/OrgStructureStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/steps/LocationsStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/steps/PayrollConfigStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/steps/EmployeesStep.tsx
  - clients/app/src/modules/hr/features/setup-wizard/components/WizardProgress.tsx
  - services/onion/contexts/hr-core/src/api/employees.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/schemas/settings.ts
  - services/onion/contexts/hr-work-schedules/src/api.rs
  - services/onion/contexts/hr-departments/src/api.rs
  - services/onion/contexts/hr-core/src/api/organizations.rs
  - services/onion/contexts/hr-payroll/src/api.rs
  - clients/app/src/modules/hr/features/employees/NewEmployee.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
---

When the shared business name appears, you cannot edit it here. Check that you are setting up the right business. Choose the time zone and currency to save as HR defaults.

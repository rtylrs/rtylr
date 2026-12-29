---
title: Payroll period and payday
summary: Enter a day of the month from 1 to 28.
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

Choose a weekly, bi-weekly or monthly period. The payday field takes a day of the month, even when the period is shorter than a month. Check the overtime setting before continuing. This step saves payroll settings without starting a payroll run.

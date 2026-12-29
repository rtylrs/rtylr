---
title: Overtime in payroll
summary: Check the overtime multiplier before enabling this option.
sources:
  - clients/app/src/modules/hr/features/settings/payroll-config/PayrollConfigSettings.tsx
  - clients/app/src/modules/hr/shared/schemas/payroll.ts
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - clients/app/src/modules/hr/features/payroll/Payroll.tsx
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
---

When enabled, a new payroll run uses the planned extra minutes on approved overtime requests and requires an overtime configuration with a multiplier. This switch does not set the multiplier or approve the hours.

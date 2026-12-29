---
title: Pay period and payday
summary: Use a whole day number from 1 to 28.
sources:
  - clients/app/src/modules/hr/features/settings/payroll-config/PayrollConfigSettings.tsx
  - clients/app/src/modules/hr/shared/schemas/payroll.ts
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - clients/app/src/modules/hr/features/payroll/Payroll.tsx
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
---

The payday is a day of the month even for a shorter pay period. Check the period before running payroll. The button on the payroll page creates a run for the full current calendar month regardless of the period selected here.

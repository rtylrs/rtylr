---
title: Deductions above gross pay
summary: Check the warning before approving the run.
sources:
  - clients/app/src/modules/hr/features/payroll/PayrollRunDetail.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/components/PayrollConfigGuard.tsx
  - services/onion/apps/api/src/main.rs
  - clients/app/src/modules/hr/features/payroll/MyPaySlips.tsx
---

The warning appears when deductions exceed the sum of base pay, overtime pay and bonuses for an employee. Compare the amounts with the employee’s pay records before you approve.

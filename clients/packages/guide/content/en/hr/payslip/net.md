---
title: Gross and net pay
summary: Compare the earnings breakdown with the recorded net amount.
sources:
  - clients/app/src/modules/hr/features/payroll/PaySlip.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/components/PayrollConfigGuard.tsx
---

Gross pay here adds base pay, overtime pay and bonuses. Subtract deductions to check the expected net amount. The net pay shown comes from the payroll record. If the amounts differ, ask the payroll team to review the entry.

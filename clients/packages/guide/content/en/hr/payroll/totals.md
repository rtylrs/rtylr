---
title: Payroll totals
summary: The status filter only changes the list.
sources:
  - clients/app/src/modules/hr/features/payroll/Payroll.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/components/PayrollConfigGuard.tsx
  - clients/app/src/modules/hr/features/payroll/PayrollRunDetail.tsx
---

Gross and net totals include all runs loaded on this page, even those hidden by the status filter. Pending Runs counts the runs in review. Open a run to check a single pay period.

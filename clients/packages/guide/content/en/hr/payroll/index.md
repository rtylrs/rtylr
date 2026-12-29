---
title: Payroll runs
summary: Review hours before starting a run.
sections:
  - trigger
  - totals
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

Payroll uses approved and locked timesheets. If a timesheet crosses the period boundary, its hours are prorated by the number of overlapping days. When overtime is enabled, it also uses approved overtime and requires an overtime multiplier. Check the records first. The run starts in review and another person must approve it.

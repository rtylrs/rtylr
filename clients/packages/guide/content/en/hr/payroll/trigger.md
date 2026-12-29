---
title: Starting a payroll run
summary: This creates a run for the full current month.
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

The button uses the first and last days of the current calendar month on your device, even if you chose a shorter pay period in settings. You cannot create a second run with the same start and end dates.

---
title: Monthly payroll figure
summary: Check actual amounts on the payroll runs.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/features/payroll/PayrollRunDetail.tsx
  - clients/app/src/modules/hr/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/hr/features/dashboard/useDashboard.ts
  - clients/app/src/modules/hr/features/dashboard/widgets/PendingApprovalsWidget.tsx
  - clients/app/src/modules/hr/features/dashboard/widgets/PayrollCostWidget.tsx
  - services/onion/contexts/hr-dashboard/src/api.rs
  - services/onion/contexts/hr-dashboard/src/application.rs
  - services/onion/contexts/hr-dashboard/src/infrastructure.rs
---

The monthly payroll figure at the top of this page displays zero without adding up payroll runs. A zero here does not mean that nobody is due pay. If you can view payroll runs, open the relevant run to check gross pay, deductions and net pay.

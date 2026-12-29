---
title: HR overview
summary: Check the underlying lists before acting on a total.
sections:
  - payroll
  - approvals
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

The staff count includes active staff. The shift count includes scheduled and ongoing shifts for today, so one person can count more than once. The open positions and new applications figures here stay at zero. Check recruitment records for current figures.

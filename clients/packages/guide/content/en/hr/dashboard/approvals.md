---
title: Pending leave requests
summary: The summary counts pending leave requests.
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

Today at a Glance counts all leave requests awaiting a decision, including earlier requests. The separate approvals widget can show other items. If you have access, check the leave list and timesheet approvals separately.

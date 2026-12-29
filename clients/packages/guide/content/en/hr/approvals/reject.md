---
title: Rejecting a timesheet
summary: Explain what needs correcting.
sources:
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-time/src/api.rs
  - services/onion/contexts/hr-time/src/application.rs
  - services/onion/contexts/hr-time/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/shared/hooks/queries/useTimesheets.ts
  - clients/app/src/modules/hr/features/timesheets/TimesheetsList.tsx
  - clients/app/src/modules/hr/features/timesheets/TimesheetDetail.tsx
  - clients/app/src/modules/hr/features/timesheets/approvals/TimesheetApprovals.tsx
---

The rejection form can send a reason with the decision. The employee’s timesheet detail does not display that reason. Make sure the employee knows what to correct. Rejection changes the status without approving the hours.

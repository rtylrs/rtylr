---
title: Approving a timesheet
summary: Approval immediately locks the timesheet without confirmation.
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

Approval can affect payroll and invoicing. Eligible draft or rejected entries are marked approved. Finance can then list billable entries that have no invoice. Check the employee and period before approving.

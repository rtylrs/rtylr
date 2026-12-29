---
title: Timesheets awaiting review
summary: Check the employee and period before deciding.
sections:
  - approve
  - reject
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

This list shows up to 20 submitted timesheets, newest periods first. There is no next page. You cannot approve your own timesheet. Verify the hours against the time records before making a decision.

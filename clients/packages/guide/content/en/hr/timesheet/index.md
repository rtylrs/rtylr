---
title: Checking a timesheet
summary: An empty breakdown does not prove that no hours were logged.
sections:
  - submit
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

This detail view receives the timesheet without its individual time entries. Check the period and compare the displayed total with your time records before submitting. Ask the reviewer to clarify any differences.

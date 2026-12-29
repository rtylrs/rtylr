---
title: Submitting for review
summary: The submit button is available on drafts.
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

Submitting sends the timesheet for review immediately. If it is rejected, this screen does not show the reviewer’s reason or offer another submission. Ask the reviewer what needs correcting.

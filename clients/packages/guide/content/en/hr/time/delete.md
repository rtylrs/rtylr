---
title: Deleting a time entry
summary: The delete button sends the request immediately.
sources:
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-time/src/api.rs
  - services/onion/contexts/hr-time/src/application.rs
  - services/onion/contexts/hr-time/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/features/time-logging/TimeLogging.tsx
  - clients/app/src/modules/hr/features/time-logging/TimeEntryForm.tsx
  - clients/app/src/modules/hr/features/time-logging/ActiveTimer.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useTimeEntries.ts
  - clients/app/src/modules/hr/shared/utils/dateRange.ts
  - clients/app/src/modules/hr/shared/schemas/timeEntries.ts
---

Only draft entries show this button. Check the date and duration first. There is no confirmation or undo here. A locked monthly timesheet can prevent deletion. If the request fails, check the entry before trying again.

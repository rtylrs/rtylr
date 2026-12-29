---
title: Stopping the timer
summary: Save the form after stopping the timer.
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

The timer is stored in this browser. Stopping it clears the timer and opens a form with the description and elapsed time rounded to the nearest minute, with a minimum of one minute. Check the date and save the form. Closing without saving loses that timer record.

---
title: Entering a duration
summary: Use hours and minutes or enter both times.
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

Enter at least one minute. For an hour and a half, enter 1 hour and 30 minutes. If you use start and end times, the end must be later on the same day. Split overnight work across the two dates.

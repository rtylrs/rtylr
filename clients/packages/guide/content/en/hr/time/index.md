---
title: Logging work time
summary: Check the entries behind the weekly total.
sections:
  - timer
  - duration
  - billable
  - delete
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

You need a linked employee profile. This page requests up to 20 entries for the current Monday to Sunday week. The total adds the entries loaded here, so it can be incomplete if you have more than 20.

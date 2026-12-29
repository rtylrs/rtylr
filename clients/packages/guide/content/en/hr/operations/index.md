---
title: Shift operations
summary: Check the schedule before relying on a shift change.
sections:
  - labor
  - gps
  - swap
  - breaks
  - alerts
sources:
  - clients/app/src/modules/hr/features/operations/Operations.tsx
  - clients/app/src/modules/hr/features/payroll/usePayroll.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrExtras.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useAvailability.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - services/onion/contexts/hr-shifts/src/api.rs
  - services/onion/contexts/hr-shifts/src/application.rs
  - services/onion/contexts/hr-shifts/src/infrastructure.rs
  - services/onion/contexts/hr-attendance/src/infrastructure.rs
  - clients/app/src/modules/hr/features/attendance/Attendance.tsx
  - clients/app/src/modules/hr/features/overtime/Overtime.tsx
---

Availability can show a recurring weekday or an exception for one date. Check the date and hours against the schedule. An empty swap or overtime list here does not confirm that there are no changes to review.

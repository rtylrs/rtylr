---
title: Requesting a shift swap
summary: This form cannot complete a swap.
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

The form asks for two people and a date, but the request leaves out the second person and the shift times. It cannot create the swap. Confirm arrangements with the manager and check each person’s schedule.

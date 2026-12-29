---
title: Location check
summary: This does not record attendance.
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

If you allow location access, the browser shows coordinates rounded to three decimal places. Even if a message says you clocked in, this check creates no attendance record. Use the attendance page to clock in and verify the time.

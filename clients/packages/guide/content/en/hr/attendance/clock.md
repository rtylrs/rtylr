---
title: Clocking in and out
summary: Check your employee profile and work location.
sources:
  - clients/app/src/modules/hr/features/shifts/useShifts.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useShifts.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrApi.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-shifts/src/api.rs
  - services/onion/contexts/hr-shifts/src/application.rs
  - services/onion/contexts/hr-shifts/src/infrastructure.rs
  - services/onion/apps/api/src/main.rs
  - clients/app/src/modules/hr/features/attendance/Attendance.tsx
  - clients/app/src/modules/hr/features/attendance/ClockInWidget.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useAttendance.ts
  - services/onion/contexts/hr-attendance/src/api.rs
  - services/onion/contexts/hr-attendance/src/application.rs
  - services/onion/contexts/hr-attendance/src/infrastructure.rs
---

You need a linked employee profile. The app automatically selects the default location or the first available one if none is marked as default. Clock out to close the active attendance record before starting another.

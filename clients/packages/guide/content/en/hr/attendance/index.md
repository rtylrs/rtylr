---
title: Attendance records
summary: Check the clock times and breaks separately.
sections:
  - clock
  - breaks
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

The duration runs from clock-in to clock-out and includes time on break. Review the break entries alongside it. Older records can have incomplete break details because the break list only loads recent entries.

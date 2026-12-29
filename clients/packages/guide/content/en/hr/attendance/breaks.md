---
title: Recording a break
summary: End your break when you return.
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

Starting a break here records a lunch break while you remain clocked in. Use the same control to end it when you return. You cannot start a second break while one is open. If you clock out during a break started in this session, the break ends automatically.

---
title: Lunch breaks
summary: Starting lunch records your own break.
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

Clock in first. The button starts a lunch break for the account you are using, even when you can see other people’s breaks. End it when you return. You cannot start another while it is open.

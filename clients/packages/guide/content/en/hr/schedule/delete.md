---
title: Removing a shift
summary: Selecting a shift offers to delete it.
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
  - clients/app/src/modules/hr/features/shifts/Schedule.tsx
  - clients/app/src/modules/hr/features/shifts/MySchedule.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useSetup.ts
---

Select the shift to see a warning. Check the employee, day and times before choosing Delete in that message. This removes the saved shift. There is no undo here.

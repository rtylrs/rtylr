---
title: Assigning a shift
summary: Check the employee, day and shift times.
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
  - services/onion/contexts/hr-shifts/src/outcomes.rs
  - services/onion/apps/worker/src/main.rs
  - clients/app/src/modules/hr/features/shifts/RosterBuilder.tsx
  - clients/app/src/modules/hr/features/shifts/MySchedule.tsx
---

Another assignment for the same day can block this one even if the hours differ. An availability warning can appear after the assignment has been saved. Check the roster before trying again and confirm approved leave separately.

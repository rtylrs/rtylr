---
title: Recording a shift outcome
summary: Check the date and times before changing the status.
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

Record whether the employee completed the shift, missed it or the shift was cancelled. Cancellation removes the assignment from the employee’s schedule. Your choice overrides automatic attendance updates. Returning to scheduled allows automatic updates again for eligible published assignments.

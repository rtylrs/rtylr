---
title: Weekly roster
summary: Check assignments for the week beginning on Monday.
sections:
  - publish
  - assign
  - outcome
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

The roster links a person and a date to an existing shift. An assignment must be published before it appears in the employee’s own schedule. Shifts saved directly on the schedule can already be visible there.

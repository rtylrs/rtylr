---
title: Daily shifts
summary: The summary always counts today’s shifts.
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
  - clients/app/src/modules/hr/features/shifts/Shifts.tsx
---

The scheduled, in progress and completed counts refer to today even when you browse a different week. Choose a day to check the shifts for that date. One person can have more than one shift.

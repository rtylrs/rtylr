---
title: Your weekly schedule
summary: Check the dates and start times for your own shifts.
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
  - clients/app/src/modules/hr/features/shifts/MySchedule.tsx
  - clients/app/src/modules/hr/features/shifts/Schedule.tsx
  - clients/app/src/modules/hr/features/shifts/RosterBuilder.tsx
---

This view combines shifts saved directly for you with published roster assignments. Cancelled shifts and unpublished assignments are left out. If a shift is missing, check the week and ask your manager whether a roster assignment still needs publishing.

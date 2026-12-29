---
title: Shift times
summary: Check both times before saving.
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

Check the day before opening the form, then choose the employee. The form starts with times from the default work schedule when available. Otherwise it can show 09:00 to 17:00. Replace those values with the actual shift times.

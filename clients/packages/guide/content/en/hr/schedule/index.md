---
title: Planning the week
summary: Saving a shift can make it visible immediately.
sections:
  - publish
  - delete
  - shift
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

Check the week and the employee before saving. A shift entered here can appear on the person’s own schedule as soon as you save it. Publishing applies to separate roster assignments. The week starts on Sunday or Monday according to HR settings.

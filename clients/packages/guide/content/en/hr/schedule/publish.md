---
title: Publishing the week
summary: Check roster assignments across the business first.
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

Publish week publishes roster assignments for the seven days starting on the first date shown. It covers the whole business, even assignments that are not shown on this schedule. Review conflicts and approved leave separately before publishing.

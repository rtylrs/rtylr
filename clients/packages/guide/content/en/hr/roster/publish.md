---
title: Publishing the roster
summary: Review the entire week before publishing.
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

This page blocks publication when it shows a scheduling conflict. Check leave and availability even if no warning appears. Publishing covers the full week across the business and makes assignments visible on personal schedules.

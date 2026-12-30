---
title: Staff and shifts
summary: Review staffing, shifts and time off together.
sections:
  - utilization
  - shifts
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/operations/Operations.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsOperations.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/operations.rs
  - services/onion/contexts/insights/src/infrastructure/operations.rs
---

The cards give a quick view of active staff, shifts and pending requests. The weekly figure covers Monday through Sunday. The shift breakdown below covers roughly the past month through today, so the two scheduled counts can differ.

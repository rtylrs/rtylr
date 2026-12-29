---
title: Review cycle details
summary: Check the period and the status filter.
sections:
  - share
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/usePerformance.ts
  - clients/app/src/modules/hr/shared/schemas/performance.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-performance/src/api.rs
  - services/onion/contexts/hr-performance/src/domain.rs
  - services/onion/contexts/hr-performance/src/application.rs
  - services/onion/contexts/hr-performance/src/infrastructure.rs
  - clients/app/src/modules/hr/features/performance/ReviewCycleDetail.tsx
---

The review list loads up to 20 reviews for this cycle, newest first. The status filter only searches that group. An empty filtered list can miss older reviews. Check the goals tab separately.

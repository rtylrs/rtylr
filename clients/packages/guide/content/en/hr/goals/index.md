---
title: Your performance goals
summary: Check the most recently created cycle before adding a goal.
sections:
  - weight
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/usePerformance.ts
  - clients/app/src/modules/hr/shared/schemas/performance.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-performance/src/api.rs
  - services/onion/contexts/hr-performance/src/domain.rs
  - services/onion/contexts/hr-performance/src/application.rs
  - services/onion/contexts/hr-performance/src/infrastructure.rs
  - clients/app/src/modules/hr/features/performance/GoalsList.tsx
---

You need a linked employee record and a review cycle. The form uses the newest cycle in the list automatically, even if it is still a draft. You cannot choose another cycle on this form.

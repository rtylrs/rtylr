---
title: Opening a review cycle
summary: Confirm only after checking the active employee list.
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/usePerformance.ts
  - clients/app/src/modules/hr/shared/schemas/performance.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-performance/src/api.rs
  - services/onion/contexts/hr-performance/src/domain.rs
  - services/onion/contexts/hr-performance/src/application.rs
  - services/onion/contexts/hr-performance/src/infrastructure.rs
  - clients/app/src/modules/hr/features/performance/Performance.tsx
  - clients/app/src/modules/hr/features/performance/CreateCycleForm.tsx
---

Opening the draft creates a draft self review for every active employee in the business. This page has no option to return the cycle to draft. Check the cycle details after opening.

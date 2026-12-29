---
title: Performance review cycles
summary: Creating a cycle and opening it are separate steps.
sections:
  - period
  - open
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

Creating and opening cycles requires employee management permission or business administrator access in HR. A new cycle starts as a draft. Check the dates and the active employee list before opening it. Opening starts the self review process for active employees across the business.

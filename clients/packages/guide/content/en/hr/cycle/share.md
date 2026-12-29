---
title: Sharing a submitted review
summary: Check the employee and review before sharing.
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

Sharing requires employee management permission or business administrator access in HR. This action immediately marks a submitted review as shared with the employee and records the time. The share button then disappears. This page offers no way to take back the action.

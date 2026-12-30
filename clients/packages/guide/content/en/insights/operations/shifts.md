---
title: Shift completion
summary: See how many scheduled shifts were marked complete.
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

Cancelled assignments are excluded from the scheduled total. The completion percentage divides completed assignments by that total. Until a shift is marked complete or recorded as a no show, you’ll see a dash instead of a percentage.

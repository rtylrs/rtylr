---
title: Staff utilization
summary: Compare scheduled hours with an estimate of available hours.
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

Shifts that end after midnight reduce the total because the report subtracts their hours. Check overnight shifts separately. Scheduled hours come from shift assignments that have not been cancelled. Available hours assume eight hours for each weekday per employee counted at the end of the period. Weekend shifts and part time schedules can make this estimate differ from actual hours worked.

---
title: Comparing revenue
summary: The previous period ends the day before the current one starts.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/revenue/Revenue.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useRevenue.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/revenue.rs
  - services/onion/contexts/insights/src/infrastructure/revenue.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
  - services/onion/contexts/insights/src/domain/span.rs
---

Both periods cover the same number of calendar days. The current range starts about 30 days ago and includes today, so a day still in progress can affect the comparison. If one amount is zero, you’ll see a dash in its place and no percentage. Check the difference when the other period has revenue.

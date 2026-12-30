---
title: Revenue
summary: Follow the daily trend and see which apps contribute sales.
sections:
  - comparison
  - sources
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

Read the trend alongside the breakdown by app. If a source is missing, the figures may be incomplete. Check the affected app before you use the total, especially when comparing one period with another. A missing source can look like a drop in sales.

---
title: Product performance
summary: Review the catalog alongside sales, margins and stock.
sections:
  - margin
  - slow
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/products/Products.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsProducts.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/products.rs
  - services/onion/contexts/insights/src/infrastructure/products.rs
---

The best sellers chart covers the last 30 days. The category breakdown starts on the first day of this month. SKU counts describe the products in your catalog. The out of stock count includes products that track inventory and have zero or negative stock. Check the best sellers and category breakdown to see what sold. A high unit count alone tells you little about profit.

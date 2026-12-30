---
title: Product margins
summary: Each range counts products with a similar margin.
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

A product with no recorded cost counts as having a 100% margin. Check missing costs before comparing ranges. For active products with a positive selling price, subtract the cost from the selling price and divide by the selling price. A product sold for $10 with a cost of $6 has a 40% margin. Each product included in a range counts once regardless of the number sold.

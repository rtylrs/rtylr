---
title: Slow movers
summary: Look for active products with no matching till order line in 60 days.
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

Check the stock shown before ordering more. A matching order line keeps a product off this list even if the order was never paid. The list shows up to 500 products by name, so check the product record too if you cannot find an item.

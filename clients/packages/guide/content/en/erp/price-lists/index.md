---
title: Price lists
summary: Review the currency and default status of each list.
sections:
  - default
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/price-lists/PriceLists.tsx
  - clients/app/src/modules/erp/features/price-lists/usePriceLists.ts
  - services/onion/contexts/erp-price-lists/src/api.rs
  - services/onion/contexts/erp-price-lists/src/application.rs
  - services/onion/contexts/erp-price-lists/src/infrastructure.rs
---

Creating a list records its name, currency and default setting. This form does not set individual product prices.

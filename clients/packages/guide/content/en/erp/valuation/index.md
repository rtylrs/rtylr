---
title: Stock valuation
summary: Stock value and cost use the same recorded unit costs.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/valuation/Valuation.tsx
  - clients/app/src/modules/erp/features/valuation/useValuation.ts
  - services/onion/contexts/erp-inventory/src/api.rs
  - services/onion/contexts/erp-inventory/src/application.rs
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
---

For active, tracked products with stock on hand at active locations, the report multiplies each remaining quantity by its recorded unit cost. Stock without a matching cost record adds no value. The item count adds up distinct products in each category and location group, so one product can count more than once.

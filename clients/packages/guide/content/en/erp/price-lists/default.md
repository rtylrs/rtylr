---
title: Default list and currency
summary: Check which lists are already marked as default.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/price-lists/PriceLists.tsx
  - clients/app/src/modules/erp/features/price-lists/usePriceLists.ts
  - services/onion/contexts/erp-price-lists/src/api.rs
  - services/onion/contexts/erp-price-lists/src/application.rs
  - services/onion/contexts/erp-price-lists/src/infrastructure.rs
---

Selecting the default option marks the new list without clearing that setting on other lists. Use a currency code such as USD. The code is stored in uppercase and a blank currency becomes USD.

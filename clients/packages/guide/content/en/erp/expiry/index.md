---
title: Expiry dates
summary: Check dates on the batches themselves before using or selling stock.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/expiry/Expiry.tsx
  - clients/app/src/modules/erp/features/expiry/useExpiry.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

This page requests the next 30 days, but the report currently returns no batch records. An empty list does not mean that all stock is within date. Check the dates for each batch at each location.

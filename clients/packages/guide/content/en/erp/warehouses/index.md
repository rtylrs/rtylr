---
title: Warehouses
summary: Keep track of the places where your business stores stock.
sections:
  - capacity
  - delete
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/warehouses/Warehouses.tsx
  - clients/app/src/modules/erp/features/warehouses/useWarehouses.ts
  - services/onion/contexts/erp-warehouses/src/api.rs
  - services/onion/contexts/erp-warehouses/src/application.rs
  - services/onion/contexts/erp-warehouses/src/infrastructure.rs
---

This form creates an active warehouse. It does not make it the default. Check which warehouse is selected when you receive or move stock.

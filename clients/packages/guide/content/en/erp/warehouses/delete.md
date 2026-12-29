---
title: Deleting a warehouse
summary: Check which point of sale locations use this warehouse first.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/warehouses/Warehouses.tsx
  - clients/app/src/modules/erp/features/warehouses/useWarehouses.ts
  - services/onion/contexts/erp-warehouses/src/api.rs
  - services/onion/contexts/erp-warehouses/src/application.rs
  - services/onion/contexts/erp-warehouses/src/infrastructure.rs
---

When a warehouse is deleted, locations linked to it lose that assignment. This action does not move stock to another warehouse. Check stock balances before confirming and review the affected locations afterwards.

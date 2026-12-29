---
title: Low stock alerts
summary: Check which active products have reached their low stock threshold.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/low-stock-alerts/LowStockAlerts.tsx
  - clients/app/src/modules/erp/features/inventory/useInventory.ts
  - services/onion/contexts/erp-inventory/src/api.rs
  - services/onion/contexts/erp-inventory/src/application.rs
  - services/onion/contexts/erp-inventory/src/infrastructure.rs
---

The list includes products with stock tracking enabled when their quantity is at or below their own threshold. Products with five units or fewer are highlighted as critical. An empty list can also mean the data could not load. Check inventory before placing an order.

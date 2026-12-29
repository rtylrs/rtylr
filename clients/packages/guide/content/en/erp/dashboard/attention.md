---
title: Low stock and critical items
summary: The critical count checks only the short list on this page.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/erp/shared/hooks/queries/useDashboardStats.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

The low stock total counts active products with tracking enabled at or below their own threshold. The dashboard lists up to five, starting with the largest shortfall. It counts those with five units or fewer as critical. Open the alerts page to check the other products.

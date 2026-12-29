---
title: Operations overview
summary: Check active products, active suppliers and purchase orders awaiting attention.
sections:
  - attention
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/erp/shared/hooks/queries/useDashboardStats.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

The pending order count includes drafts, sent orders and partially received orders. The recent orders panel shows up to three orders. The leading categories are ranked by active product count.

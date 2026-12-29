---
title: Deleting a brand
summary: Check the products that use this brand before you confirm.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/brands/Brands.tsx
  - clients/app/src/modules/erp/features/brands/useBrands.ts
  - clients/app/src/modules/erp/shared/components/QuickAddProductModal.tsx
  - services/onion/contexts/erp-brands/src/api.rs
  - services/onion/contexts/erp-brands/src/application.rs
  - services/onion/contexts/erp-brands/src/infrastructure.rs
---

Deleting removes the brand from the catalog choices. The confirmation does not let you select a replacement. If you need to switch brands, update the affected products first.

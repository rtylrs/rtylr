---
title: Barcode previews
summary: Use this page to check label layouts only. The bars cannot be scanned.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/barcodes/Barcodes.tsx
  - clients/app/src/modules/erp/shared/components/BarcodeSvg.tsx
  - clients/app/src/modules/erp/features/products/useProducts.ts
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

Select products and set the number of copies per product. Each preview uses the product barcode or, if it is missing, the SKU. Printing opens the browser’s print dialog. Use a scannable label from another source for checkout.

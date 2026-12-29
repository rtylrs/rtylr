---
title: Adding one variant
summary: Choose the parent product and check the sale price before creating the variant.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/variants/Variants.tsx
  - clients/app/src/modules/erp/features/products/useVariants.ts
  - clients/app/src/modules/erp/features/products/components/VariantMatrix.tsx
  - clients/app/src/modules/erp/features/products/ProductDetail.tsx
  - services/onion/contexts/erp-variants/src/api.rs
  - services/onion/contexts/erp-variants/src/application.rs
  - services/onion/contexts/erp-variants/src/infrastructure.rs
---

Enter a name that distinguishes this version and use the SKU to identify it. Enter a sale price. You can enter zero, but you cannot leave the field blank. The new variant starts active with zero stock and zero cost. This form leaves the barcode and attributes empty.

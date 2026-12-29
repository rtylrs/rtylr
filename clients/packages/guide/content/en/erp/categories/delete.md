---
title: Deleting a category
summary: Products in the category will lose that assignment.
sources:
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/categories/Categories.tsx
  - clients/app/src/modules/erp/features/categories/useCategories.ts
  - clients/app/src/modules/erp/shared/components/QuickAddProductModal.tsx
  - services/onion/contexts/erp-categories/src/api.rs
  - services/onion/contexts/erp-categories/src/application.rs
  - services/onion/contexts/erp-categories/src/infrastructure.rs
---

Confirming removes the category and clears it from the products that use it. The products remain in your catalog. If you only want to change the name, rename the category instead.

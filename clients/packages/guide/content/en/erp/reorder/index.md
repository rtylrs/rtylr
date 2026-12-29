---
title: Reorder suggestions
summary: Review the suggested quantity before you order.
sources:
  - services/onion/contexts/erp-products/src/domain.rs
  - clients/app/src/modules/erp/routes.tsx
  - clients/app/src/modules/erp/features/reorder/Reorder.tsx
  - clients/app/src/modules/erp/features/reorder/useReorderSuggestions.ts
  - clients/app/src/modules/erp/shared/components/QuickAddProductModal.tsx
  - services/onion/contexts/erp-products/src/api.rs
  - services/onion/contexts/erp-products/src/application.rs
  - services/onion/contexts/erp-products/src/infrastructure.rs
---

The list shows up to 100 active, tracked products at or below their low stock threshold, starting with the largest shortfall. The product field Reorder point sets the suggested quantity. If it is zero, the suggestion is twice the threshold. The calculation does not subtract stock on hand. Confidence is always low. Check sales and delivery times separately because the report does not calculate them.

---
title: Menu item details
summary: Saving changes the shared product record.
sections:
  - category
  - photo
  - price
  - sku
  - stock
  - prep
sources:
  - clients/app/src/router.tsx
  - clients/app/src/features/menu/Menu.tsx
  - clients/app/src/features/menu/Components/CreateItem.tsx
  - clients/app/src/features/menu/Components/MenuCategories.tsx
  - clients/app/src/shared/hooks/queries/useMenu.ts
  - clients/app/src/shared/hooks/queries/useMenuBuilder.ts
  - clients/app/src/modules/erp/features/categories/useCategories.ts
  - services/onion/contexts/pos-register/src/api/menu.rs
  - services/onion/contexts/pos-register/src/infrastructure/menu.rs
  - services/onion/contexts/erp-stock-transfers/src/infrastructure/pos.rs
  - services/onion/contexts/erp-categories/src/api.rs
  - services/onion/contexts/erp-categories/src/application.rs
  - services/onion/contexts/erp-categories/src/infrastructure.rs
  - services/onion/contexts/hub-menu/src/api.rs
  - services/onion/contexts/hub-menu/src/application.rs
  - services/onion/contexts/hub-menu/src/infrastructure.rs
---

When editing an item, every save sets stock to the number shown, even if you only changed the name. Check the current quantity first so you do not put sold units back into stock. New items start active. You can change availability when editing. Enter a name and check the description and price. Review the description before saving edits. Text beginning with “SKU ” can be left out when the form opens and then cleared on save. Preparation time is saved separately.

---
title: Delete a category
summary: Deleting the category leaves its products without that assignment.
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

Check which products belong to this category before confirming. The change also affects Operations. Products stay in the catalog, but recreating a category with the same name does not restore their assignments. Rename the category if only its name needs to change.

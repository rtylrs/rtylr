---
title: Organize categories
summary: Menu and Operations share the same categories.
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

Choose a distinct name. The form ignores differences in capitalization when checking for duplicates. Renaming a category changes its label for the products in it. The arrows save a new category order, without moving products between categories.

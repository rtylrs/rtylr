---
title: Product code
summary: Leave the SKU blank to generate a code when creating the item.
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

Leave the SKU blank to generate a code when creating the item. The name is uppercased. The prefix keeps A to Z and 0 to 9, with other characters separating groups with a dash. It uses up to 12 characters or ITEM if none remain. A random suffix follows. Enter your own code now if you use an existing numbering system. This form does not offer the SKU field on edits.

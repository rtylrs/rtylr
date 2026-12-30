---
title: Item availability
summary: Hiding an item deactivates the shared product.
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

Avoid Hide if anyone else owns any of the stock, even if your business owns none. The list does not identify owners. Even after a refresh, hiding the wrong row can replace your business’s stock with another owner’s quantity. For stock owned only by your business, refresh and check the name, price and current quantity first. Hiding sends all three again and can overwrite newer changes. It deactivates the shared product in the point of sale across branches. The item leaves this list on refresh. Once it disappears, you cannot turn it back on from Menu.

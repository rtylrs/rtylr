---
title: Stock on hand
summary: Check the latest stock before every edit. Saving can reverse the stock change from a recent sale.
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

Every time you save an existing item, the number shown becomes the target for stock your business owns across all locations. Exclude stock owned by others. A blank field sets the target to zero. Check the current total before saving. If you sold two units after opening the form, saving the old number can put those two units back. The difference applies at the default location. A decrease can fail if that location has too little. Check fractional quantities in Operations before saving.

---
title: Orders received in Operations
summary: Check for an existing bill before creating another one.
sources:
  - clients/app/src/modules/finance/features/bills/Bills.tsx
  - clients/app/src/modules/finance/shared/components/MoneyDisplay.tsx
  - clients/app/src/modules/finance/features/bills/useBills.ts
  - clients/app/src/modules/finance/shared/hooks/queries/useErpReceivedPurchaseOrders.ts
  - services/onion/contexts/erp-purchases/src/api.rs
  - services/onion/contexts/finance-bills/src/api.rs
  - services/onion/contexts/finance-bills/src/domain.rs
  - services/onion/contexts/finance-bills/src/infrastructure.rs
  - services/onion/contexts/finance-bills/src/application.rs
---

This section lists purchase orders marked as received. It does not check each order against bills already entered. Compare the order number and amount with your records before adding a bill. The section shows up to five order numbers from the first page of results.

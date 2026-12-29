---
title: Identifying the supplier
summary: Choose a supplier record or enter a name.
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

Select an existing supplier to link the bill to that record and use its name. If you enter a vendor name instead, the bill keeps the name without a supplier link. Check for an existing record before entering the name by hand.

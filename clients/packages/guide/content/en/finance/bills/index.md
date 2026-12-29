---
title: Bills
summary: Check the bills your business owes suppliers.
sections:
  - supplier
  - erp
  - payment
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

The outstanding figure adds the bill amounts for pending and overdue bills in the list. The total combines currencies without converting them. Check each bill’s currency and remaining balance. If part of a bill has already been paid, the original bill amount can be higher than the balance left to pay.

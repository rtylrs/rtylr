---
title: Recording bill payments
summary: Record payments already made. This action sends no money.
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

Record payments you have already made. This action sends no money. Check your selections across pages, then choose the method and date. The date cannot be in the future in the business time zone. Each bill is recorded separately for its full remaining balance. If some updates fail, only the failed bills stay selected. Check them before retrying.

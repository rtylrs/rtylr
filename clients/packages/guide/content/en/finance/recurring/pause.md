---
title: Pausing a schedule
summary: Check the next date before resuming.
sources:
  - clients/app/src/modules/finance/features/recurring-invoices/RecurringInvoices.tsx
  - clients/app/src/modules/finance/features/recurring-invoices/useRecurringInvoices.ts
  - services/onion/apps/worker/src/main.rs
  - services/onion/contexts/finance-recurring/src/api.rs
  - services/onion/contexts/finance-recurring/src/application.rs
  - services/onion/contexts/finance-recurring/src/domain.rs
  - services/onion/contexts/finance-recurring/src/infrastructure.rs
---

Pausing stops new drafts from being generated and keeps existing invoices in place. The next invoice date stays the same. If that date has passed when you resume, the schedule can generate a draft for that earlier date.

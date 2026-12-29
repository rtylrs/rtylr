---
title: Setting the next invoice date
summary: Choose the issue date for the next draft.
sources:
  - clients/app/src/modules/finance/features/recurring-invoices/RecurringInvoices.tsx
  - clients/app/src/modules/finance/features/recurring-invoices/useRecurringInvoices.ts
  - services/onion/apps/worker/src/main.rs
  - services/onion/contexts/finance-recurring/src/api.rs
  - services/onion/contexts/finance-recurring/src/application.rs
  - services/onion/contexts/finance-recurring/src/domain.rs
  - services/onion/contexts/finance-recurring/src/infrastructure.rs
---

Check the template, then choose how often to create a draft. The next invoice date becomes the issue date. The time between the template’s issue date and due date determines when payment is due on the new draft.

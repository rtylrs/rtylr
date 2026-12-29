---
title: Recurring invoices
summary: Use an existing invoice to prepare new drafts on a schedule.
sections:
  - schedule
  - pause
sources:
  - clients/app/src/modules/finance/features/recurring-invoices/RecurringInvoices.tsx
  - clients/app/src/modules/finance/features/recurring-invoices/useRecurringInvoices.ts
  - services/onion/apps/worker/src/main.rs
  - services/onion/contexts/finance-recurring/src/api.rs
  - services/onion/contexts/finance-recurring/src/application.rs
  - services/onion/contexts/finance-recurring/src/domain.rs
  - services/onion/contexts/finance-recurring/src/infrastructure.rs
---

A recurring schedule uses a saved invoice as its template. When the schedule comes due, the app can create a new draft with the client and items from that invoice. Review each draft before sending it. The schedule itself sends no email to the client.

---
title: Saving and sending
summary: Save & Send tries to mark the invoice as sent without emailing the client.
sources:
  - clients/app/src/modules/finance/features/invoices/useInvoices.ts
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/domain.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - clients/app/src/modules/finance/shared/components/ClientSelect.tsx
  - clients/app/src/modules/finance/shared/components/LineItemRow.tsx
  - clients/app/src/modules/finance/shared/components/TaxBreakdown.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useWorkProjects.ts
  - clients/app/src/modules/finance/shared/lib/sendChecks.ts
---

Save as Draft keeps the invoice in draft form. Save & Send creates a draft and then tries to mark it as Sent. Neither choice emails the client. If you have permission to send invoices, open the saved invoice, check the client’s email address and use Send or Send again.

If the client has no email address, Save & Send asks you to confirm before saving.

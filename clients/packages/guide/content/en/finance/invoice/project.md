---
title: Changing the Work project
summary: Correct the project link even after payment.
sources:
  - clients/app/src/modules/finance/features/invoices/useInvoices.ts
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/domain.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - clients/app/src/modules/finance/features/invoices/InvoiceDetail.tsx
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useWorkProjects.ts
  - clients/app/src/modules/finance/shared/components/SendInvoiceModal.tsx
  - clients/app/src/modules/finance/shared/components/RecordPaymentModal.tsx
  - clients/app/src/modules/finance/shared/hooks/queries/useInvoices.ts
---

Choose another Work project or clear the link if this invoice belongs to no project. You can change the link on a paid invoice if you have permission to edit it. A cancelled or void invoice keeps its existing link.

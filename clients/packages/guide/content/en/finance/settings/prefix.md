---
title: Invoice prefix
summary: Choose a short prefix for invoice numbers.
sources:
  - clients/app/src/modules/finance/features/settings/Settings.tsx
  - clients/app/src/modules/finance/shared/hooks/useFinanceSettings.ts
  - clients/app/src/modules/finance/features/invoices/NewInvoice.tsx
  - services/onion/contexts/finance-invoices/src/infrastructure/draft.rs
  - services/onion/contexts/finance-invoices/src/domain/draft.rs
  - services/onion/contexts/finance-quotes/src/infrastructure.rs
  - services/onion/contexts/finance-settings/src/api.rs
  - services/onion/contexts/finance-settings/src/domain.rs
  - services/onion/contexts/finance-settings/src/infrastructure.rs
---

Use up to 16 characters. Start with an English letter or a digit. The remaining characters can also include a hyphen, slash or underscore. Check the example before changing the prefix. Each prefix and issue year has its own sequence. Changing only the case keeps the same count. Returning to an earlier prefix resumes its count for that year.

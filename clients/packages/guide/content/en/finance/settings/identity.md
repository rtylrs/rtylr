---
title: Business details in Finance
summary: Check the name, billing email and brand color.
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

The business details you save in Finance are shared across devices. Check the billing email carefully. It is separate from the client email used to send an invoice. Use the color picker or enter a number sign followed by six hexadecimal digits.

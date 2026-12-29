---
title: Finance settings
summary: Check the defaults shared across the business.
sections:
  - identity
  - prefix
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

These settings apply to the business. Check the invoice notes and numbering before saving. The business currency and default tax rate are shown for reference here. If you have permission to manage tax rates, you can change the default on the tax rates page.

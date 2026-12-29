---
title: Quotes
summary: Check the client, amount and expiry date before you create a quote.
sections:
  - status
sources:
  - clients/app/src/modules/finance/features/quotes/Quotes.tsx
  - clients/app/src/modules/finance/features/quotes/useQuotes.ts
  - services/onion/contexts/finance-quotes/src/api.rs
  - services/onion/contexts/finance-quotes/src/application.rs
  - services/onion/contexts/finance-quotes/src/domain.rs
  - services/onion/contexts/finance-quotes/src/infrastructure.rs
---

A new quote starts as a draft. Enter the client’s name, a positive amount and the date the offer expires. Check the amount and expiry date together. If you later convert the quote to an invoice, that date can determine the payment deadline.

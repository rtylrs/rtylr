---
title: Accepting and converting a quote
summary: Mark Accepted records acceptance. Convert creates a draft invoice.
sources:
  - clients/app/src/modules/finance/features/quotes/Quotes.tsx
  - clients/app/src/modules/finance/features/quotes/useQuotes.ts
  - services/onion/contexts/finance-quotes/src/api.rs
  - services/onion/contexts/finance-quotes/src/application.rs
  - services/onion/contexts/finance-quotes/src/domain.rs
  - services/onion/contexts/finance-quotes/src/infrastructure.rs
---

Use Mark Accepted on a sent quote to record the client’s acceptance. Convert then creates a draft invoice and marks the quote as converted. The expiry date becomes the due date unless it falls before the invoice date. In that case, payment is due on the invoice date. Without an expiry date, the invoice is due 30 days after issue.

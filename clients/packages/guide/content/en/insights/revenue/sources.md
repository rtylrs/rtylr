---
title: Where revenue comes from
summary: An invoice can contribute to CRM revenue.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/revenue/Revenue.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useRevenue.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/revenue.rs
  - services/onion/contexts/insights/src/infrastructure/revenue.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
  - services/onion/contexts/insights/src/domain/span.rs
---

Sales in currencies other than the business currency are left out. Sales include till orders, store orders in eligible stages and paid invoices. A paid invoice for a customer with a won deal or signed contract can appear under CRM. Invoices linked to till orders are excluded from the invoice calculation so those sales do not count twice.

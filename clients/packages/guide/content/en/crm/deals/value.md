---
title: Set the deal value
summary: Enter the total for the selected billing period.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/Deals.tsx
  - clients/app/src/modules/crm/features/sales/DealDetail.tsx
  - clients/app/src/modules/crm/features/sales/components/DealModals.tsx
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/deals.rs
  - services/onion/contexts/crm-sales/src/domain/deals.rs
  - services/onion/contexts/crm-sales/src/infrastructure/deals.rs
  - services/onion/contexts/crm-sales/src/domain/contracts.rs
  - services/onion/contexts/crm-sales/src/infrastructure/contracts.rs
---

Product quantities do not calculate the amount. Enter a name and a positive whole quantity for each product. For a monthly deal worth $100 each month, enter $100. The first-year value will be $1,200. Yearly and one-time amounts count once.

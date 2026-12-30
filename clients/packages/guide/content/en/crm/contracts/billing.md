---
title: Contract amount and seats
summary: Enter the full amount for the billing period, regardless of seat count.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/Contracts.tsx
  - clients/app/src/modules/crm/features/sales/components/ContractModal.tsx
  - clients/app/src/modules/crm/features/sales/DealDetail.tsx
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/domain.rs
  - services/onion/contexts/crm-sales/src/infrastructure.rs
  - services/onion/contexts/crm-sales/src/api/contracts.rs
  - services/onion/contexts/crm-sales/src/domain/contracts.rs
  - services/onion/contexts/crm-sales/src/infrastructure/contracts.rs
  - services/onion/contexts/crm-sales/src/infrastructure/deals.rs
---

Seats are recorded separately and do not multiply the value. Monthly billing uses the amount as monthly recurring revenue. Yearly billing divides it by twelve. One-time billing adds no monthly recurring revenue.

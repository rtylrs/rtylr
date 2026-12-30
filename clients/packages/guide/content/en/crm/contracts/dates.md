---
title: Contract dates
summary: The signature date records signing separately from the contract term.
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

The end date cannot be earlier than the start date. Leave the signature date empty for a draft. Entering a signature date marks the contract as signed even if its start date is in the future.

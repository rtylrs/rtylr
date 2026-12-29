---
title: Link a deal
summary: Choose a won deal before filling in the contract, or leave the contract unlinked.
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

The list requests the 100 newest won deals, including deals with a contract. Check existing contracts first. A second signed contract for the same sale can double the recurring revenue recorded for that sale. Selecting a deal can replace unsaved terms with details from the deal. Clearing the selection keeps the current terms, so review them again. You cannot change this link in the edit form.

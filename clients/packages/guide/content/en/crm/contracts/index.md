---
title: Sales contracts
summary: The signature date separates signed contracts from drafts.
sections:
  - deal
  - billing
  - dates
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

Use the status filter to find unsigned drafts or signed agreements. A signer’s name alone does not mark a contract as signed. Check the plan and dates before editing an existing record.

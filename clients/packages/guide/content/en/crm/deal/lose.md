---
title: Record a loss
summary: Choose or enter a reason before closing the deal.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/features/sales/DealDetail.tsx
  - clients/app/src/modules/crm/features/sales/components/DealModals.tsx
  - clients/app/src/modules/crm/features/sales/Deals.tsx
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

A lost deal leaves the open pipeline and counts in the win rate for its closing period. It remains available for review. If you reopen it, the loss reason is cleared.

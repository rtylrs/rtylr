---
title: Delete a deal
summary: Deletion removes activities linked directly to this deal and its follow-up tasks.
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

Contracts cannot be deleted. Even a draft blocks deal deletion. Deleting a deal removes all its CRM tasks and activities, including calls, emails, meetings and notes. This includes tasks linked during lead conversion. A linked Work task with added data such as comments or files remains as an ordinary task. The lead returns to connected status and loses its conversion date. Company and contact changes remain. There is no undo.

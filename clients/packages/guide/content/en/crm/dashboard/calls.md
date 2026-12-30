---
title: Calls and follow-ups
summary: A reached call does not necessarily mean a sale.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/dashboard/Dashboard.tsx
  - clients/app/src/modules/crm/features/dashboard/ActivityChart.tsx
  - clients/app/src/modules/crm/features/dashboard/BarList.tsx
  - clients/app/src/modules/crm/features/sales/data/queries.ts
  - clients/app/src/modules/crm/features/sales/data/model.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCrmDashboard.ts
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - services/onion/contexts/crm-sales/src/api.rs
  - services/onion/contexts/crm-sales/src/application.rs
  - services/onion/contexts/crm-sales/src/api/work.rs
  - services/onion/contexts/crm-sales/src/api/deals.rs
  - services/onion/contexts/crm-sales/src/infrastructure/activity.rs
  - services/onion/contexts/crm-sales/src/infrastructure/search.rs
  - services/onion/contexts/crm-sales/src/infrastructure/work.rs
  - services/onion/contexts/crm-sales/src/infrastructure/deals.rs
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
---

A connection, callback, booked meeting or expression of no interest counts as reached. The percentage uses all recorded calls, including repeat attempts. Follow-ups count leads due today or overdue, excluding qualified and disqualified leads. A lead with several tasks counts once.

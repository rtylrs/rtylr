---
title: Choose a period and representative
summary: The 7, 30 or 90 days apply to activity and closed results.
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

Open value and stage figures use the default pipeline or the first if there is no default. Follow-ups due are current. Calls count toward the person who recorded them. Deals count toward their assigned representative. These can be different people.

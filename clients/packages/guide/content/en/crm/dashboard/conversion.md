---
title: Win rate and won value
summary: Win rate is the share of closed deals won during the period.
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

Wins and losses span all pipelines. Three wins and one loss give a win rate of 75 percent. Won value counts monthly amounts twelve times and yearly or one-time amounts once. The average win amount and time to win below the stages use a separate period starting 90 days ago. These two averages cover only the pipeline shown.

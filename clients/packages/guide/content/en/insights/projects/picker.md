---
title: Choosing a project
summary: The selection changes the project in the page address.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/projects/ProjectDashboardPage.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsDashboard.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - clients/app/src/modules/insights/shared/components/ProjectDashboardPanel.tsx
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/dashboard.rs
  - services/onion/contexts/insights/src/application/dashboard.rs
  - services/onion/contexts/flow-insights/src/infrastructure/projects.rs
  - services/onion/contexts/finance-reports/src/infrastructure.rs
---

A private project may be missing from the list even if you can open it directly. If someone shares a project link, access still depends on your permissions. A project that loads from the link can appear alongside the other choices.

---
title: Project dashboard
summary: Review one Work project at a time.
sections:
  - picker
  - invoices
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

Choose a project to review progress, late tasks and hours logged. The invoice section appears only if you can view invoices in Finance. If the project list is empty, check which projects you can open in Work before assuming there are none.

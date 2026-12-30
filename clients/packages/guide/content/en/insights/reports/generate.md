---
title: Revenue report request
summary: The queued message only acknowledges the request.
sources:
  - clients/app/src/modules/insights/routes.tsx
  - clients/app/src/modules/insights/features/reports/Reports.tsx
  - clients/app/src/modules/insights/shared/hooks/queries/useInsightsReports.ts
  - clients/app/src/modules/insights/shared/utils/dateRange.ts
  - services/onion/contexts/insights/src/api.rs
  - services/onion/contexts/insights/src/domain.rs
  - services/onion/contexts/insights/src/infrastructure.rs
  - services/onion/contexts/insights/src/api/reports.rs
  - services/onion/contexts/insights/src/domain/reports.rs
  - services/onion/contexts/insights/src/infrastructure/revenue.rs
  - services/onion/contexts/insights/src/infrastructure/sales.rs
---

The page asks for a PDF and can show a queued message. This action does not currently create a background job or provide a download link. If you need the figures, use the separate CSV export if your permissions allow it.

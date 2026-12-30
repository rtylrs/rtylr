---
title: Reports
summary: Review templates and choose how to request revenue figures.
sections:
  - export
  - generate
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

The templates describe reports. The revenue buttons work separately from that list. Use the CSV export if you need a file now and have permission to export. A message that a report is queued does not mean a PDF will arrive.

---
title: Revenue CSV
summary: Download daily revenue in hundredths.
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

The CSV lists dates and amounts. Divide each amount by 100. For USD, 1250 means $12.50. The range starts about 30 days ago and includes today. If a sales source fails to load, the export fails instead of giving you a partial file.

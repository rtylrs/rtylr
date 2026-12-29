---
title: Report dates and scope
summary: Choose an end date no more than 366 days after the start.
sources:
  - clients/app/src/modules/hr/features/reports/Reports.tsx
  - clients/app/src/modules/hr/features/reports/ReportTable.tsx
  - clients/app/src/modules/hr/features/reports/useReports.ts
  - clients/app/src/modules/hr/shared/services/hrApi.ts
  - clients/app/src/modules/hr/shared/schemas/reports.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/contexts/hr-reports/src/api.rs
  - services/onion/contexts/hr-reports/src/application.rs
  - services/onion/contexts/hr-reports/src/domain.rs
  - services/onion/contexts/hr-reports/src/infrastructure.rs
---

The end date can match the start date. Use the department and location filters to narrow the request. Headcount counts currently active employees whose records were created by the end date. The start date does not narrow that report. A report with more than 5,000 rows is rejected. Try a shorter period or a narrower selection.

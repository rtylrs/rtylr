---
title: HR reports
summary: Generate a fresh report after changing the filters.
sections:
  - generate
  - export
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

Choose a report and dates, then generate the results. Changing dates alone does not update an existing report. Check the results before exporting, especially if an attempt to generate a new report failed.

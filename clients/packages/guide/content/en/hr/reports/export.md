---
title: Exporting a report
summary: Both formats use the generated results.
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

Use CSV for a spreadsheet and PDF for a formatted report. The PDF uses the date range from the successful request. Generate again after changing the dates. Keep downloaded employee information where only authorized people can see it.

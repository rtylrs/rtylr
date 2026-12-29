---
title: Organization chart
summary: If you manage staff, check actual managers in Reporting lines.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/features/departments/OrgChart.tsx
  - clients/app/src/modules/hr/features/staff/ReportingLines.tsx
---

The chart arranges people by staff ID. It places the first person at the top and divides the others into branches. The position of a person in this chart does not confirm their job title or who reports to them.

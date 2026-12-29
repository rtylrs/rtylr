---
title: Reporting lines
summary: Check who reports to whom before changing an assignment.
sections:
  - manager
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - clients/app/src/modules/hr/features/staff/ReportingLines.tsx
---

Find the staff member whose reporting line you want to change. The person listed beside them is their manager. Check the individual assignment here, even if you have already checked who heads the department or looked at the organization chart.

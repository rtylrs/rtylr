---
title: Choosing a manager
summary: This reporting line can affect visibility in Work.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - services/onion/contexts/hr-staff/src/api.rs
  - services/onion/contexts/hr-staff/src/application.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - services/onion/contexts/flow-workspaces/src/infrastructure/people.rs
  - clients/app/src/modules/hr/features/staff/StaffEdit.tsx
---

Choose the person this staff member reports to. Work can use both this assignment and the department manager when deciding which managers are connected to a project. Removing one reporting line does not necessarily remove every connection.

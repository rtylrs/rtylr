---
title: Employee directory
summary: Search one page at a time.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
  - services/onion/contexts/hr-core/src/api/employees.rs
  - services/onion/contexts/hr-core/src/api.rs
  - services/onion/contexts/hr-core/src/application.rs
  - services/onion/contexts/hr-core/src/infrastructure.rs
  - clients/app/src/modules/hr/features/employees/Employees.tsx
---

The search box checks the employee records on the current page. If you see no matches, clear the search, change pages if available and search again. Check each record’s status because the status filter does not narrow these results. Check for an existing record before adding the same person again.

---
title: Reading the salary
summary: A dash does not mean the employee has no pay.
sources:
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/lib/hrPermissions.ts
  - clients/app/src/modules/hr/shared/hooks/queries/useEmployees.ts
  - services/onion/contexts/hr-core/src/api/employees.rs
  - services/onion/contexts/hr-core/src/api.rs
  - services/onion/contexts/hr-core/src/application.rs
  - services/onion/contexts/hr-core/src/infrastructure.rs
  - clients/app/src/modules/hr/features/employees/EmployeeDetail.tsx
  - clients/app/src/modules/hr/features/staff/StaffEdit.tsx
  - services/onion/contexts/hr-staff/src/api.rs
  - clients/app/src/modules/hr/features/documents/DocumentVault.tsx
  - clients/app/src/modules/hr/shared/components/DocumentUpload.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useDocuments.ts
  - services/onion/contexts/hr-documents/src/api.rs
  - services/onion/contexts/hr-documents/src/application.rs
---

This screen needs a currency to display a salary or hourly rate. The employee details it receives do not include that currency, so you may see a dash even when pay is recorded. Ask someone with access to verify the amounts in the staff record.

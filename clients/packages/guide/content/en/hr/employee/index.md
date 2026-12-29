---
title: Employee details
summary: Check the selected employee before opening their documents.
sections:
  - compensation
  - upload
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

Use the employment details to check the contract type and hire date. A name can appear in place of a missing job title. Before uploading a document, check the employee’s name and email so the file goes to the right record.

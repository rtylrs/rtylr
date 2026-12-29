---
title: Adding an employee document
summary: Set the document details before choosing the file.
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

You need permission to manage employees to save the document. Check the employee, document type and expiry date first. Selecting or dropping a file starts the upload. The document uses the file name if you leave Document Name blank. Check that it appears in the list before trying again.

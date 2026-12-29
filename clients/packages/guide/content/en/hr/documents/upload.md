---
title: Uploading a document
summary: Check with HR before uploading a confidential file.
sources:
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrExtras.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/apps/api/src/main.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/features/documents/Documents.tsx
  - clients/app/src/modules/hr/shared/components/DocumentUpload.tsx
  - clients/app/src/modules/hr/features/staff/useStaff.ts
  - clients/packages/api/src/upload.ts
  - services/onion/contexts/hr-documents/src/api.rs
  - services/onion/contexts/hr-documents/src/application.rs
  - services/onion/contexts/hr-documents/src/infrastructure.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
---

The file uploads before this screen checks the employee selection. The form uses the staff number as the employee number. If they differ, the document could be linked to the wrong employee or fail to save. Saving requires employee management permission. The picker only shows names. Confirm both numbers with HR and check the document type before choosing a file.

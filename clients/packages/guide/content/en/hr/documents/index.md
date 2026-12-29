---
title: Employee documents
summary: The employee selection is for uploads.
sections:
  - upload
  - delete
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

Selecting a person does not filter the document list. This page requests up to 20 records and checks separately for up to 20 documents expiring within 30 days or already expired. Check the name and dates on the document itself.

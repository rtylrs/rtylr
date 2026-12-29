---
title: Deleting a document record
summary: Check the employee and file name before confirming.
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

You need employee management permission. Confirming deletes the HR record. This action does not delete the linked file from its storage location. There is no undo on this page.

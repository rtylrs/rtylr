---
title: Choosing the profile to keep
summary: The primary profile keeps its contact information.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/MergeCustomers.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
---

Choose the primary profile as the one you want to keep. The other profile is removed. Despite the preview wording, its tags and notes are not copied to the primary profile. Its contact details and consent choices do not replace the primary customer’s. Preserve any details you need before merging.

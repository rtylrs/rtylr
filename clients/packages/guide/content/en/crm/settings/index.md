---
title: CRM settings
summary: These settings are shared across the business.
sections:
  - timezone
  - sender
  - consent
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/settings/Settings.tsx
  - clients/app/src/modules/crm/features/customers/CreateCustomer.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useCrmSettings.ts
  - clients/app/src/modules/crm/shared/schemas/settings.ts
  - services/onion/contexts/crm-settings/src/api.rs
  - services/onion/contexts/crm-settings/src/application.rs
  - services/onion/contexts/crm-settings/src/domain.rs
  - services/onion/contexts/crm-settings/src/infrastructure.rs
---

Only an owner or administrator can save changes here. Saving submits the time zone, sender details and default consent setting together. Check all three before saving.

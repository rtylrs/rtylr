---
title: CRM time zone
summary: Check the time zone before saving other changes.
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

When CRM has no specific time zone, it can display the business time zone. Saving the form can store that choice separately in CRM. If the business changes time zones, check this setting again.

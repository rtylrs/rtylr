---
title: Default consent
summary: This setting does not update individual customer permissions.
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

The new customer form starts with all three consent boxes clear, even when this setting is on. Turning the default on does not prove a customer agreed to receive messages. Turning it off does not unsubscribe existing customers. Check each customer’s contact preferences for the channel you intend to use.

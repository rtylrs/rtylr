---
title: Sender details
summary: The sender name and email address are separate from the SMS sender ID.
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

Enter the name and address you want to use for email. The SMS sender ID is for text messages. Saving these details does not send a test message or confirm which sender a recipient will see.

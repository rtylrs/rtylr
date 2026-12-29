---
title: Recording contact preferences
summary: Providing an address or number does not turn on consent.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/CreateCustomer.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
---

Email updates, SMS updates and marketing are separate choices. All three are initially off. Select only the options the customer agreed to. Marketing consent can make an active record with an email address eligible for email campaigns, even when email updates are off.

---
title: Adding a customer
summary: Enter a name and at least one contact method.
sections:
  - consent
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

Enter the customer’s full name. The first word becomes the first name and the remaining words become the last name. You need an email address or a phone number to continue past the contact step. Check for an existing profile before creating another record.

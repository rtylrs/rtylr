---
title: Changing contact preferences
summary: The three choices are stored separately.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/customers/CustomerProfile.tsx
  - clients/app/src/modules/crm/features/customers/EditCustomerModal.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomers.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCustomerOutstandingBalance.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useLoyalty.ts
  - services/onion/contexts/crm-customers/src/api.rs
  - services/onion/contexts/crm-customers/src/application.rs
  - services/onion/contexts/crm-customers/src/infrastructure.rs
  - services/onion/contexts/crm-customers/src/infrastructure/loyalty.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
  - services/onion/contexts/finance-invoices/src/api.rs
  - services/onion/contexts/finance-invoices/src/infrastructure.rs
---

Check email, SMS and marketing preferences individually before saving. For email campaigns, the audience check uses marketing consent and an email address. Turning off email updates alone does not clear marketing consent. Record only the choices the customer has made.

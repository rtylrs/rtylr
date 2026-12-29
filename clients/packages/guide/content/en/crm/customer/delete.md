---
title: Deleting a customer
summary: Deletion also removes feedback, loyalty transactions and timeline entries.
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

Deleting the customer removes the profile and related CRM history, including campaign send records. Linked sales records such as leads, deals and contracts lose their link to the customer. There is no undo here. If two profiles belong to the same person, review the merge option before deleting either one.

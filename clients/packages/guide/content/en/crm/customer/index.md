---
title: Customer profile
summary: Use this profile to check a customer’s activity and contact preferences.
sections:
  - balance
  - export
  - delete
  - points
  - consent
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

Check the customer’s identity before changing notes, tags or points. A similar name can belong to someone else. The timeline shows recorded activity for this profile. Load more entries to look further back. Lifetime spending and the amount still due measure different things.

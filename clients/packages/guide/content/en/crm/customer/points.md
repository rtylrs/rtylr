---
title: Changing the points balance
summary: Points adjustments from this profile currently fail.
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

The profile currently cannot send all the details required for a points adjustment. An award is meant to increase the balance and a deduction to reduce it. Check the recorded balance and history before promising a change. Do not repeat a failed adjustment.

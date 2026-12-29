---
title: Outstanding balance
summary: The amount due comes from linked Finance invoices.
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

This amount adds up the balances due on invoices linked to this customer. It excludes drafts, voided invoices and cancellations. The profile only shows positive totals. Mixed currencies or an incomplete invoice list can hide the balance. Check Finance before assuming a missing balance means nothing is due.

---
title: Approving payroll
summary: The person who started the run cannot approve it.
sources:
  - clients/app/src/modules/hr/features/payroll/PayrollRunDetail.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
  - clients/app/src/modules/hr/routes.tsx
  - clients/app/src/modules/hr/shared/components/PayrollConfigGuard.tsx
  - services/onion/apps/api/src/main.rs
  - clients/app/src/modules/hr/features/payroll/MyPaySlips.tsx
---

Selecting Approve Run submits the decision immediately. The run must be in review and cannot include inactive employees. You need payroll management permission. After approval, employees with linked accounts can see their own pay slips.

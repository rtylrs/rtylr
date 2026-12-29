---
title: Downloading payroll data
summary: The CSV includes individual pay details.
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

The file contains employee IDs, hours, base pay, overtime pay, deductions, bonuses and net pay for this run. Store it where only people authorized to see payroll can open it. Downloading leaves the run status unchanged.

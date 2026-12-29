---
title: Reviewing a payroll run
summary: Check the period and each employee’s pay before approval.
sections:
  - approve
  - journal
  - export
  - deductions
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

Review hours, base pay, overtime, bonuses and deductions for each employee. Approval and posting to the Finance journal are separate actions. Downloading the CSV does neither.

---
title: Posting to the Finance journal
summary: Check the approved run before posting.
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

This records the run in the Finance journal. Gross and net totals must both be positive, and net pay cannot exceed gross pay. An inactive employee can block posting. If the result is unclear, check the journal before trying again.

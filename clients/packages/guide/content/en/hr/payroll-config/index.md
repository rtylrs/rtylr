---
title: Payroll configuration
summary: Save the settings before starting payroll.
sections:
  - payday
  - overtime
sources:
  - clients/app/src/modules/hr/features/settings/payroll-config/PayrollConfigSettings.tsx
  - clients/app/src/modules/hr/shared/schemas/payroll.ts
  - clients/app/src/modules/hr/shared/hooks/queries/usePayroll.ts
  - clients/app/src/modules/hr/features/payroll/Payroll.tsx
  - services/onion/contexts/hr-payroll/src/api.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
---

This form saves the pay period, payday and overtime setting. Starting a payroll run is a separate action on the payroll page.

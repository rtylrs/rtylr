---
title: Overtime requests
summary: Check the date and minutes before submitting.
sections:
  - planned
  - decision
sources:
  - clients/app/src/modules/hr/features/overtime/Overtime.tsx
  - clients/app/src/modules/hr/features/overtime/OvertimeRequestForm.tsx
  - clients/app/src/modules/hr/shared/hooks/queries/useOvertime.ts
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - services/onion/contexts/hr-overtime/src/api.rs
  - services/onion/contexts/hr-overtime/src/application.rs
  - services/onion/contexts/hr-overtime/src/domain.rs
  - services/onion/contexts/hr-payroll/src/application.rs
  - services/onion/contexts/hr-payroll/src/infrastructure.rs
---

Request extra time for your linked employee record. Enter the date, planned extra minutes and a reason. The request starts as pending. When overtime is enabled for payroll, approved requests can affect pay.

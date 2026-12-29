---
title: Planned extra minutes
summary: Enter only the additional time in whole minutes.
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

For an extra hour and a half, enter 90. Leave out your regular shift. Payroll uses planned minutes from approved requests when it calculates overtime, so check the amount carefully.

---
title: Overtime decisions
summary: Check the employee, date and minutes before approving.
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

You cannot approve your own request. Approval here is final and uses the configured default overtime multiplier. Rejection requires a reason, but this screen sends none. Check the status after an error and contact HR if the request is still pending.

---
title: Benefit plans and enrollment
summary: Check the employee cost and your status before enrolling.
sources:
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/services/hrExtras.ts
  - clients/app/src/modules/hr/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - services/onion/apps/api/src/main.rs
  - clients/app/src/modules/hr/features/benefits/Benefits.tsx
  - clients/app/src/modules/hr/shared/components/BenefitPlanCard.tsx
  - services/onion/contexts/hr-benefits/src/api.rs
  - services/onion/contexts/hr-benefits/src/application.rs
  - services/onion/contexts/hr-benefits/src/infrastructure.rs
---

The monthly amount on the card is the employee cost. A successful enrollment becomes active immediately for your linked employee record. Check the status in the enrollment list. A cancelled enrollment can still make the card look enrolled. Ask HR before trying to enroll again.

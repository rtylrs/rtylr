---
title: Progress and overdue items
summary: The percentage is rounded to a whole number.
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useOnboarding.ts
  - services/onion/contexts/hr-onboarding/src/api.rs
  - services/onion/contexts/hr-onboarding/src/domain.rs
  - services/onion/contexts/hr-onboarding/src/application.rs
  - services/onion/contexts/hr-onboarding/src/infrastructure.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/features/onboarding/OnboardingManagement.tsx
---

The page divides the number of items marked complete by all items on the checklist. A checklist with no items shows zero. An unfinished item counts as overdue only when it has a due date before today. Items due today are not overdue. Older completed items can still count as overdue because they use a different status.

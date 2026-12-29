---
title: Employee checklist overview
summary: The page counts staff and shows one checklist per match.
sections:
  - progress
sources:
  - clients/app/src/modules/hr/shared/hooks/queries/useOnboarding.ts
  - services/onion/contexts/hr-onboarding/src/api.rs
  - services/onion/contexts/hr-onboarding/src/domain.rs
  - services/onion/contexts/hr-onboarding/src/application.rs
  - services/onion/contexts/hr-onboarding/src/infrastructure.rs
  - services/onion/contexts/hr-staff/src/infrastructure.rs
  - clients/app/src/modules/hr/features/onboarding/OnboardingManagement.tsx
---

The page total counts staff records. For each person on that page, the screen looks up checklists using their staff number as the employee number and shows only the most recently triggered checklist. Check the employee number before following up, as the numbers can differ.

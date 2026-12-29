---
title: Overall rating
summary: Each of the three scores counts equally.
sources:
  - clients/app/src/modules/hr/shared/hooks/useHrExtras.ts
  - clients/app/src/modules/hr/shared/lib/hrPeopleMappers.ts
  - clients/app/src/modules/hr/features/reviews/ReviewForm.tsx
  - clients/app/src/modules/hr/features/reviews/Reviews.tsx
  - services/onion/contexts/hr-reviews/src/api.rs
  - services/onion/contexts/hr-reviews/src/infrastructure.rs
  - services/onion/contexts/hr-reviews/src/application.rs
  - clients/app/src/modules/hr/features/performance/Performance.tsx
---

The overall score is the average of the goals, values and skills ratings, rounded to the nearest whole star. For example, 4, 4 and 3 give an overall score of 4.

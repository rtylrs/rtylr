---
title: Customer feedback
summary: The average rating uses reviews only.
sections:
  - score
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/feedback/Feedback.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useFeedback.ts
  - clients/app/src/modules/crm/shared/schemas/feedback.ts
  - services/onion/contexts/crm-feedback/src/api.rs
  - services/onion/contexts/crm-feedback/src/application.rs
  - services/onion/contexts/crm-feedback/src/infrastructure.rs
---

The response count includes other types of feedback. A zero average can mean there are no reviews. Check the individual reviews before interpreting the average.

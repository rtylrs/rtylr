---
title: Net Promoter Score
summary: The score compares the shares of promoters and detractors.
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

Ratings of 9 or 10 count as promoters and ratings below 7 as detractors. Ratings of 7 or 8 count only toward the total number of NPS responses. The score subtracts the detractor percentage from the promoter percentage and rounds the result. Zero can mean equal shares or no NPS responses.

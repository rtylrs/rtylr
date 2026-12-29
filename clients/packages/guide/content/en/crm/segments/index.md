---
title: Customer segments
summary: A customer can count toward several segments.
sections:
  - quick
  - delete
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/segments/Segments.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useSegments.ts
  - clients/app/src/modules/crm/shared/schemas/segments.ts
  - clients/app/src/modules/crm/shared/lib/segmentRules.ts
  - clients/app/src/modules/crm/shared/components/crm.tsx
  - clients/app/src/modules/crm/features/campaigns/Campaigns.tsx
  - clients/app/src/modules/crm/features/campaigns/EmailCampaign.tsx
  - clients/app/src/modules/crm/shared/hooks/queries/useCampaigns.ts
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - services/onion/contexts/crm-segments/src/api.rs
  - services/onion/contexts/crm-segments/src/application.rs
  - services/onion/contexts/crm-segments/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/api.rs
  - services/onion/contexts/crm-campaigns/src/application.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
---

The total adds the counts on the segment cards. It can count the same person more than once, and saved counts may be out of date. Open a segment to check the current matches.

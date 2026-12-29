---
title: Match every rule
summary: A customer must meet all the conditions.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/segments/SegmentBuilder.tsx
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

Compare total spending, visits or loyalty points with a number. Greater than and less than both exclude the value itself. For a loyalty tier, choose whether the tier must match or differ. Enter Bronze, Silver, Gold or Platinum with the initial capital letter. Two rules requiring different tiers at the same time leave the group empty.

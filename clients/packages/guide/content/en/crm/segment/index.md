---
title: Check segment members
summary: Review the matching customers before using a segment.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/segments/SegmentDetail.tsx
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

If the list is empty, refresh it to check for matches again. Otherwise, scroll to load more customers. A blank trend or a dash for average spending means the figure is unavailable. Do not send a campaign intended only for this group. Saving the campaign can remove the segment restriction.

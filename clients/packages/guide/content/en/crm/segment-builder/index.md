---
title: Build a segment
summary: Choose active customers by combining conditions.
sections:
  - rules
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

Give the segment a name that explains who belongs in it. The rules determine membership. The color you choose is not saved with the segment, so use the name to recognize it later.

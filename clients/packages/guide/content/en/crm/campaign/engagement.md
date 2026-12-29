---
title: Delivery, opens and clicks
summary: Delivery uses sends as its base. Opens and clicks use deliveries.
sources:
  - clients/app/src/modules/crm/routes.tsx
  - clients/app/src/modules/crm/shared/lib/clients.ts
  - clients/packages/api/src/client.ts
  - clients/app/src/modules/crm/features/campaigns/Campaigns.tsx
  - clients/app/src/modules/crm/features/campaigns/EmailCampaign.tsx
  - clients/app/src/modules/crm/features/campaigns/SMSCampaign.tsx
  - clients/app/src/modules/crm/features/campaigns/CampaignDetail.tsx
  - clients/app/src/modules/crm/features/campaigns/SendCampaignModal.tsx
  - clients/app/src/modules/crm/features/campaigns/campaignActions.ts
  - clients/app/src/modules/crm/shared/hooks/queries/useCampaigns.ts
  - clients/app/src/modules/crm/shared/components/crm.tsx
  - clients/app/src/modules/crm/shared/services/crmApi.ts
  - clients/app/src/modules/crm/shared/schemas/campaigns.ts
  - services/onion/contexts/crm-campaigns/src/api.rs
  - services/onion/contexts/crm-campaigns/src/application.rs
  - services/onion/contexts/crm-campaigns/src/infrastructure.rs
  - services/onion/contexts/crm-campaigns/src/domain/delivery.rs
  - services/onion/contexts/crm-campaigns/src/api/legacy.rs
  - services/onion/contexts/crm-campaigns/src/api/delivery.rs
---

The delivery rate compares deliveries with messages sent. Open and click rates compare the recorded opens and clicks with deliveries. The list instead compares opens with sends, so its rate can differ. The current report supplies no daily breakdown, so the chart can be empty even when the totals show activity.
